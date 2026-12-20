//! Per-task package resolution shared by CLI, QuickJS, NDJSON and MCP.
use crate::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    sync::Mutex,
};
use tempfile::TempDir;

#[derive(Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Core,
    #[default]
    Air,
}

pub const PRIMARY: &[&str] = &[];

// Each top-level task owns its own workspace. Locks distinguish abandoned
// workspaces from concurrent tasks, even across independent CLI processes.
struct Run {
    _lease: File,
    dir: TempDir,
}
impl Run {
    fn open(home: &Path) -> Result<Self> {
        let root = home.join("air");
        fs::create_dir_all(&root)?;
        let gate = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(home.join("air.lock"))?;
        gate.lock()?;
        for item in fs::read_dir(&root)? {
            let item = item?;
            if !item.file_type()?.is_dir()
                || !item.file_name().to_string_lossy().starts_with("run-")
            {
                continue;
            }
            let lease = item.path().join("lease");
            match File::options().write(true).open(lease) {
                Ok(f) if f.try_lock().is_ok() => drop(f),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                _ => continue,
            }
            let _ = fs::remove_dir_all(item.path());
        }
        let dir = tempfile::Builder::new().prefix("run-").tempdir_in(root)?;
        let lease = File::create_new(dir.path().join("lease"))?;
        lease.lock()?;
        Ok(Self { _lease: lease, dir })
    }
}

type Slot = OnceLock<Result<PathBuf, String>>;
#[derive(Clone, Default)]
pub struct Manager(Arc<Task>);
#[derive(Default)]
struct Task {
    run: OnceLock<Result<Run, String>>,
    slots: Mutex<BTreeMap<String, Arc<Slot>>>,
}

impl Runtime {
    pub fn task(&self) -> Self {
        Self {
            manager: Manager::default(),
            ..self.clone()
        }
    }
    // Release archives ship a trusted platform catalog with pinned ZIP
    // hashes. Discovery is local, even before the first initialization.
    pub(crate) fn initial_state(&self) -> Result<State> {
        let mut state = State::default();
        let index = std::env::current_exe()?.with_file_name("air.json");
        if index.try_exists()? {
            let doc: Value = serde_json::from_slice(&fs::read(index)?)?;
            ensure!(doc["schema"] == 1, "invalid Air catalog");
            for mut entry in doc["packages"]
                .as_array()
                .context("packages")?
                .iter()
                .cloned()
            {
                validate(&entry)?;
                let id = s(&entry, "id")?.to_owned();
                ensure!(
                    entry["target"] == platform()
                        && s(&entry, "url")?.starts_with("https://")
                        && s(&entry, "sha256")?.len() == 64,
                    "invalid release asset {id}"
                );
                entry["source"] = json!("release");
                ensure!(
                    state.catalog.insert(id, entry).is_none(),
                    "duplicate release package"
                );
            }
        }
        Ok(state)
    }
    pub fn set_mode(&self, mode: Mode, limit: &Limit) -> Result<Value> {
        self.commit(|st| {
            let mut result = json!({"changed":0});
            if mode == Mode::Core {
                let mut names: BTreeSet<String> = st.catalog.keys().cloned().collect();
                for v in st.installed.values() {
                    ensure!(v["network"] != true, "Core requires offline tools");
                    ensure!(
                        sha(&self.payload(v)?, limit)? == v["payloadSha256"],
                        "damaged package {}, run package repair",
                        v["id"]
                    );
                }
                ensure!(
                    st.catalog.values().all(|v| v["network"] != true),
                    "Core requires offline tools"
                );
                for pkg in known() {
                    let id = s(pkg, "id")?;
                    ensure!(
                        st.installed.contains_key(id) || names.contains(id),
                        "Core requires {id}. Configure a complete registry or use the Core archive"
                    );
                }
                names.retain(|id| !st.installed.contains_key(id));
                if !names.is_empty() {
                    result = self.stage(
                        st,
                        &names.into_iter().collect::<Vec<_>>(),
                        None,
                        None,
                        "install",
                        limit,
                    )?;
                }
            }
            st.mode = mode;
            result["mode"] = json!(mode);
            result["installed"] = json!(st.installed.keys().collect::<Vec<_>>());
            Ok(result)
        })
    }
    pub fn remove_packages(&self, names: &[String]) -> Result<Value> {
        let paths = self.commit(|st| {
            ensure!(st.mode == Mode::Air, "switch to Air before removing tools");
            let mut paths = vec![];
            for id in names {
                let pkg = st
                    .installed
                    .remove(id)
                    .with_context(|| format!("not installed: {id}"))?;
                let dir = s(&pkg, "dir")?;
                ensure!(
                    dir.starts_with("pkg-")
                        && dir.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'),
                    "invalid package directory"
                );
                paths.push(self.home.join(dir));
                st.requested.remove(id);
            }
            Ok(paths)
        })?;
        for path in paths {
            if path.try_exists()? {
                fs::remove_dir_all(&path).with_context(|| {
                    format!("deactivated but could not delete {}", path.display())
                })?;
            }
        }
        Ok(json!({"removed":names}))
    }
    pub(crate) fn operation<'a>(&self, st: &'a State, id: &str) -> Result<(&'a Value, &'a Value)> {
        let local = st.installed.values();
        let other = st
            .catalog
            .iter()
            .filter(|(k, _)| !st.installed.contains_key(*k))
            .map(|(_, v)| v)
            .chain(known().iter().filter(|v| {
                let key = v["id"].as_str().unwrap();
                !st.installed.contains_key(key) && !st.catalog.contains_key(key)
            }))
            .filter(|_| st.mode == Mode::Air);
        for pkg in local.chain(other) {
            if let Some(op) = pkg["operations"]
                .as_array()
                .context("operations")?
                .iter()
                .find(|op| op["id"] == id)
            {
                return Ok((pkg, op));
            }
        }
        bail!("unknown operation {id}")
    }

    pub(crate) fn prepare(&self, st: &State, pkg: &Value, limit: &Limit) -> Result<PathBuf> {
        if st.mode == Mode::Core {
            // Core dispatches straight to the installed worker. Only an explicit
            // doctor or installation checks its health.
            return self.payload(pkg);
        }
        let id = s(pkg, "id")?;
        if self.auto && !st.installed.contains_key(id) && st.catalog.contains_key(id) {
            self.install(&[id.into()], None, None, "install", limit)?;
            return self.prepare(&self.state()?, pkg, limit);
        }
        let mut seen = BTreeSet::new();
        let mut pending = vec![id.to_owned()];
        let mut path = None;
        while let Some(key) = pending.pop() {
            if !seen.insert(key.clone()) {
                continue;
            }
            let entry = st.installed.get(&key).or_else(|| st.catalog.get(&key));
            let Some(entry) = entry else {
                bail!(
                    "{}",
                    json!({"code":"missing_package","package":key,"installable":false,"message":"Configure a trusted registry or use a release archive"})
                )
            };
            pending.extend(deps(entry)?);
            let exe = self.resolve_package(st, entry, limit)?;
            if key == id {
                path = Some(exe)
            }
        }
        path.context("empty package plan")
    }
    fn resolve_package(&self, st: &State, entry: &Value, limit: &Limit) -> Result<PathBuf> {
        let id = s(entry, "id")?;
        let slot = self
            .manager
            .0
            .slots
            .lock()
            .unwrap()
            .entry(id.to_owned())
            .or_default()
            .clone();
        let resolve = || -> Result<PathBuf> {
            limit.check()?;
            ensure!(!self.offline || entry["network"] != true, "network denied");
            if st.installed.contains_key(id) {
                let path = self.payload(entry)?;
                if path.is_file() && sha(&path, limit)? == entry["payloadSha256"] {
                    return Ok(path);
                }
            }
            if self.offline && !Path::new(s(entry, "url")?).is_absolute() {
                bail!(
                    "{}",
                    json!({"code":"missing_package","package":id,"source":entry["source"],"installable":false,"message":"network disabled"})
                )
            }
            let run = self
                .manager
                .0
                .run
                .get_or_init(|| Run::open(&self.home).map_err(|e| format!("{e:#}")))
                .as_ref()
                .map_err(|e| anyhow!("{e}"))?;
            let dir = self.fetch(&mut entry.clone(), run.dir.path(), limit)?;
            // The enclosing Run removes all of its workers together.
            Ok(executable(&dir.keep(), entry))
        };
        let path = slot
            .get_or_init(|| resolve().map_err(|e| format!("{e:#}")))
            .as_ref()
            .map_err(|e| anyhow!("{e}"))?;
        limit.check()?;
        Ok(path.clone())
    }

    // Speculative work only resolves packages. Script calls and side effects
    // remain in JS order. A dynamic invocation goes through the same slots.
    pub(crate) fn with_prefetch<T>(
        &self,
        code: &str,
        limit: &Limit,
        body: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        let st = self.state()?;
        if st.mode == Mode::Core || self.auto {
            return body();
        }
        let mut plan = Vec::new();
        let mut seen = BTreeSet::new();
        for id in references(code) {
            if let Ok((pkg, _)) = self.operation(&st, &id) {
                let key = s(pkg, "id")?;
                if seen.insert(key.to_owned()) {
                    plan.push(pkg);
                }
            }
        }
        let plan = Mutex::new(plan.into_iter());
        std::thread::scope(|scope| {
            for _ in 0..seen.len().min(4) {
                scope.spawn(|| {
                    loop {
                        let next = plan.lock().unwrap().next();
                        let Some(pkg) = next else { break };
                        let _ = self.prepare(&st, pkg, limit);
                    }
                });
            }
            body()
        })
    }
}

// Recognize direct calls and literal invoke IDs, skipping quoted text and
// comments. Unknown syntax is left to normal runtime dispatch.
fn references(code: &str) -> Vec<String> {
    static TOKENS: OnceLock<regex::Regex> = OnceLock::new();
    let re=TOKENS.get_or_init(||regex::Regex::new(r#"(?://[^\n]*|(?s:/\*.*?\*/)|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|\x60(?:\\.|[^\x60\\])*\x60)|\bscovil\s*\.\s*(?:invoke\s*\(\s*["']([\w-]+\.[\w-]+)["']|(\w+)\s*\.\s*(\w+)\s*\()"#).unwrap());
    re.captures_iter(code)
        .filter_map(|c| {
            if let Some(id) = c.get(1) {
                return Some(id.as_str().into());
            }
            let mut id = format!("{}.", c.get(2)?.as_str());
            for ch in c[3].chars() {
                if ch.is_ascii_uppercase() {
                    id.push('-')
                }
                id.push(ch.to_ascii_lowercase());
            }
            Some(id)
        })
        .collect()
}

#[test]
fn script_hints() {
    assert_eq!(
        references(
            r#"// scovil.pdf.merge()
        "scovil.image.info()"; /*scovil.text.read()*/
        await scovil.pdf.fromImages({});
        await scovil.invoke('units.convert',input);
        scovil[group][method](input)"#
        ),
        ["pdf.from-images", "units.convert"]
    );
}
