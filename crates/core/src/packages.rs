use crate::*;
use semver::{Version, VersionReq};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::{Read, Write},
};
use tempfile::NamedTempFile;

pub type Entries = BTreeMap<String, Value>;
#[derive(Default, Serialize, Deserialize, Clone)]
pub struct State {
    #[serde(default)]
    pub mode: Mode,
    pub registries: BTreeMap<String, String>,
    pub catalog: Entries,
    pub installed: Entries,
    pub requested: BTreeSet<String>,
    #[serde(default)]
    pub previous: Option<(Entries, BTreeSet<String>)>,
}
pub fn platform() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}
pub fn sha(path: &Path, limit: &Limit) -> Result<String> {
    let mut file = File::open(path)?;
    let mut h = Sha256::new();
    let mut block = [0; 65536];
    loop {
        limit.check()?;
        let n = file.read(&mut block)?;
        if n == 0 {
            break;
        }
        h.update(&block[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
fn valid(name: &str) -> bool {
    !name.is_empty()
        && name.len() < 80
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}
pub(crate) fn deps(v: &Value) -> Result<Vec<String>> {
    Ok(serde_json::from_value(v["dependencies"].clone())?)
}
pub fn validate(v: &Value) -> Result<()> {
    let id = s(v, "id")?;
    ensure!(
        valid(id)
            && id != "core"
            && v["protocol"] == 1
            && matches!(s(v, "entry")?, "worker" | "js"),
        "invalid package manifest"
    );
    Version::parse(s(v, "version")?)?;
    ensure!(
        VersionReq::parse(s(v, "runtime")?)?.matches(&Version::parse(env!("CARGO_PKG_VERSION"))?),
        "incompatible runtime"
    );
    ensure!(
        v["platforms"]
            .as_array()
            .context("platforms")?
            .contains(&json!(platform())),
        "incompatible platform"
    );
    for dep in deps(v)? {
        ensure!(valid(&dep), "bad dependency")
    }
    for op in v["operations"].as_array().context("operations")? {
        let (group, name) = s(op, "id")?
            .split_once('.')
            .context("expected group.name")?;
        ensure!(
            valid(group)
                && valid(name)
                && op["inputSchema"]["properties"].is_object()
                && op["outputSchema"].is_object(),
            "bad operation"
        );
    }
    Ok(())
}
fn check_set(entries: &Entries, complete: bool) -> Result<()> {
    let mut names = BTreeSet::new();
    for v in entries.values() {
        if complete {
            for dep in deps(v)? {
                ensure!(entries.contains_key(&dep), "{} requires {dep}", v["id"])
            }
        }
        for op in v["operations"].as_array().context("operations")? {
            ensure!(
                names.insert(s(op, "id")?),
                "duplicate operation {}",
                op["id"]
            )
        }
    }
    Ok(())
}
fn read_zip(path: &Path, dest: &Path) -> Result<Value> {
    let mut zip = zip::ZipArchive::new(File::open(path)?)?;
    ensure!(zip.len() <= 256, "too many ZIP members");
    let mut seen = BTreeSet::new();
    let mut remaining = 512u64 << 20;
    for i in 0..zip.len() {
        let f = zip.by_index(i)?;
        let name = f.name()?.into_owned();
        // Use a flat allow-list so Windows devices, ADS and ambiguous paths never reach extraction.
        ensure!(
            matches!(
                name.as_str(),
                "manifest.json"
                    | "worker"
                    | "worker.exe"
                    | "worker.js"
                    | "LICENSE"
                    | "THIRD-PARTY.txt"
            ) && seen.insert(name.clone())
                && !f.is_symlink()
                && f.is_file()
                && f.size() <= remaining,
            "unsafe ZIP entry: {name}"
        );
        let mut out = File::create_new(dest.join(name))?;
        let n = std::io::copy(&mut f.take(remaining + 1), &mut out)?;
        ensure!(n <= remaining, "ZIP limit");
        remaining -= n;
    }
    let manifest: Value = serde_json::from_reader(
        std::io::BufReader::new(File::open(dest.join("manifest.json"))?).take(1 << 20),
    )?;
    validate(&manifest)?;
    Ok(manifest)
}
pub fn engines_present(v: &Value) -> bool {
    v["engines"].as_array().is_some_and(|list| {
        list.iter().all(|name| {
            name.as_str().is_some_and(|engine| {
                std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).any(|dir| {
                    dir.join(format!("{engine}{}", std::env::consts::EXE_SUFFIX))
                        .is_file()
                })
            })
        })
    })
}
pub fn executable(dir: &Path, v: &Value) -> PathBuf {
    dir.join(if v["entry"] == "js" {
        "worker.js"
    } else if cfg!(windows) {
        "worker.exe"
    } else {
        "worker"
    })
}
fn check_url(url: &str) -> Result<()> {
    ensure!(
        url.starts_with("https://")
            && !url.contains(['@', '?', '#', '\\'])
            && !url.chars().any(char::is_whitespace),
        "expected credential-free HTTPS URL"
    );
    Ok(())
}
impl Runtime {
    pub fn state(&self) -> Result<State> {
        let p = self.home.join("state.json");
        if !p.try_exists()? {
            return self.initial_state();
        }
        Ok(serde_json::from_slice(&fs::read(p)?)?)
    }
    pub fn commit<T>(&self, mutate: impl FnOnce(&mut State) -> Result<T>) -> Result<T> {
        fs::create_dir_all(&self.home)?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.home.join("state.lock"))?;
        lock.lock()?;
        let mut state = self.state()?;
        let before = (state.installed.clone(), state.requested.clone());
        let result = mutate(&mut state)?;
        if state.installed != before.0 || state.requested != before.1 {
            // A physical uninstall invalidates the corresponding rollback.
            state.previous = if before.0.keys().any(|k| !state.installed.contains_key(k)) {
                None
            } else {
                Some(before)
            }
        }
        check_set(&state.installed, true)?;
        check_set(&state.catalog, false)?;
        if state.mode == Mode::Core {
            ensure!(
                state.installed.values().all(|v| v["network"] != true),
                "Core requires offline tools"
            );
            for pkg in known() {
                ensure!(
                    state.installed.contains_key(s(pkg, "id")?),
                    "Core requires every package. Switch to Air first"
                );
            }
        }
        let mut file = NamedTempFile::new_in(&self.home)?;
        serde_json::to_writer_pretty(&mut file, &state)?;
        file.as_file().sync_all()?;
        file.persist(self.home.join("state.json"))?;
        Ok(result)
    }
    pub fn download(&self, url: &str, out: &mut File, max: u64, limit: &Limit) -> Result<()> {
        use std::io::{Seek, SeekFrom};
        let copy = |mut src: Box<dyn Read>, dst: &mut File| -> Result<()> {
            let mut size = 0;
            let mut buf = [0; 65536];
            loop {
                limit.check()?;
                let n = src.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                size += n as u64;
                ensure!(size <= max, "download too large");
                dst.write_all(&buf[..n])?;
            }
            Ok(())
        };
        if Path::new(url).is_absolute() {
            return copy(Box::new(File::open(url)?), out);
        }
        check_url(url)?;
        ensure!(!self.offline, "network disabled");
        for retry in 0..3 {
            limit.check()?;
            out.set_len(0)?;
            out.seek(SeekFrom::Start(0))?;
            let config = ureq::Agent::config_builder()
                .https_only(true)
                .max_redirects(5)
                .timeout_global(Some(limit.remaining()))
                .build();
            let agent = ureq::Agent::new_with_config(config);
            match agent.get(url).header("User-Agent", "scovil").call() {
                Ok(r) => {
                    if copy(Box::new(r.into_body().into_reader()), out).is_ok() {
                        return Ok(());
                    }
                }
                Err(ureq::Error::StatusCode(403 | 429)) => {
                    bail!("registry denied access or rate limited, retry later")
                }
                Err(ureq::Error::StatusCode(n)) if n < 500 => bail!("HTTP status {n}"),
                Err(_) => {}
            }
            std::thread::sleep(Duration::from_millis(200 << retry));
        }
        bail!("download failed after three attempts")
    }
    pub fn registry(&self, add: Option<(String, String)>, remove: Option<String>) -> Result<Value> {
        self.commit(|state| {
            if let Some(name) = remove {
                ensure!(state.registries.remove(&name).is_some(), "unknown registry");
                state.catalog.retain(|_, v| v["source"] != name);
                return Ok(json!(state.registries));
            }
            if add.is_none() && state.registries.is_empty() {
                return Ok(json!(state.registries));
            }
            if let Some((name, mut url)) = add {
                ensure!(
                    valid(&name) && !state.registries.contains_key(&name),
                    "invalid or duplicate registry"
                );
                if url.starts_with("https://") {
                    check_url(&url)?
                } else {
                    url = fs::canonicalize(url)?.to_string_lossy().into_owned()
                }
                state.registries.insert(name, url);
            }
            state.catalog.clear();
            for (name, index) in &state.registries {
                let mut next = Some(index.clone());
                for _ in 0..32 {
                    let Some(page) = next.take() else { break };
                    let mut file = NamedTempFile::new_in(&self.home)?;
                    self.download(
                        &page,
                        file.as_file_mut(),
                        8 << 20,
                        &Limit::new(self.timeout),
                    )?;
                    let doc: Value =
                        serde_json::from_reader(std::io::BufReader::new(file.reopen()?))?;
                    ensure!(doc["schema"] == 1, "unsupported registry");
                    let resolve = |asset: &str| -> Result<String> {
                        if asset.starts_with("https://") {
                            check_url(asset)?;
                            return Ok(asset.to_owned());
                        }
                        ensure!(
                            !asset.contains(['/', '\\', ':']) && !matches!(asset, "." | ".." | ""),
                            "expected sibling filename"
                        );
                        if page.starts_with("https://") {
                            Ok(format!("{}/{}", page.rsplit_once('/').unwrap().0, asset))
                        } else {
                            Ok(Path::new(&page)
                                .with_file_name(asset)
                                .to_string_lossy()
                                .into_owned())
                        }
                    };
                    for mut entry in doc["packages"]
                        .as_array()
                        .context("packages")?
                        .iter()
                        .cloned()
                    {
                        if entry["target"] != platform() {
                            continue;
                        }
                        validate(&entry)?;
                        let id = s(&entry, "id")?.to_owned();
                        entry["url"] = json!(resolve(s(&entry, "url")?)?);
                        entry["source"] = json!(name);
                        ensure!(
                            s(&entry, "sha256")?.len() == 64
                                && state.catalog.insert(id.clone(), entry).is_none(),
                            "invalid checksum or duplicate package {id}"
                        );
                    }
                    next = doc["next"].as_str().map(resolve).transpose()?;
                }
                ensure!(next.is_none(), "registry pagination limit");
            }
            Ok(json!(state.registries))
        })
    }
    pub fn health(&self, v: &Value, exe: &Path, limit: &Limit) -> Result<()> {
        self.check_payload(v, exe, limit)?;
        for engine in v["engines"].as_array().context("engines")? {
            let engine = engine.as_str().context("engine name")?;
            ensure!(
                matches!(engine, "ffmpeg" | "ffprobe"),
                "unrecognized engine"
            );
            process::check_command(engine, &["-version"], limit)
                .with_context(|| format!("missing or unhealthy {engine}"))?;
        }
        Ok(())
    }
    fn check_payload(&self, v: &Value, exe: &Path, limit: &Limit) -> Result<()> {
        ensure!(
            exe.is_file() && sha(exe, limit)? == v["payloadSha256"],
            "missing or damaged payload"
        );
        if v["entry"] == "worker" {
            ensure!(
                process::run_worker(exe, "health", &json!({}), limit)?["healthy"] == true,
                "health check failed"
            )
        } else {
            js::compile(&fs::read_to_string(exe)?)?
        }
        Ok(())
    }
    pub fn install(
        &self,
        names: &[String],
        local: Option<&Path>,
        pins: Option<&Value>,
        mode: &str,
        limit: &Limit,
    ) -> Result<Value> {
        self.commit(|state| self.stage(state, names, local, pins, mode, limit))
    }

    // All dependency changes are applied to the transaction's private state.
    // Keep the staging directories alive until every worker is healthy.
    pub(crate) fn stage(
        &self,
        state: &mut State,
        names: &[String],
        local: Option<&Path>,
        pins: Option<&Value>,
        mode: &str,
        limit: &Limit,
    ) -> Result<Value> {
        let mut available = state.catalog.clone();
        let mut roots = names.to_vec();
        if mode == "repair" {
            available = state.installed.clone()
        }
        if let Some(path) = local {
            let path = path.canonicalize()?;
            let temp = tempfile::tempdir_in(&self.home)?;
            let mut v = read_zip(&path, temp.path())?;
            let id = s(&v, "id")?.to_string();
            v["sha256"] = json!(sha(&path, limit)?);
            v["url"] = json!(path);
            v["source"] = json!("local");
            roots.push(id.clone());
            available.insert(id, v);
        }
        if let Some(pins) = pins {
            for (id, hash) in pins["hashes"].as_object().context("lock hashes")? {
                ensure!(
                    available.get(id).is_some_and(|v| &v["sha256"] == hash),
                    "lock mismatch: {id}"
                );
                roots.push(id.clone());
            }
        }
        let mut todo = roots.clone();
        let mut seen = BTreeSet::new();
        let mut staged = vec![];
        while let Some(id) = todo.pop() {
            limit.check()?;
            if !seen.insert(id.clone()) {
                continue;
            }
            if !roots.contains(&id) && state.installed.contains_key(&id) {
                continue;
            }
            let mut entry = available
                .get(&id)
                .with_context(|| format!("package not found: {id}"))?
                .clone();
            if let Some(old) = state.installed.get(&id) {
                if mode != "repair"
                    && old["sha256"] == entry["sha256"]
                    && self.payload(old)?.is_file()
                {
                    continue;
                }
                if mode == "update" {
                    let next = Version::parse(s(&entry, "version")?)?;
                    let current = Version::parse(s(old, "version")?)?;
                    ensure!(
                        old["source"] == entry["source"] && next > current,
                        "refusing changed source, downgrade or republished version"
                    )
                }
            } else {
                ensure!(mode != "update", "not installed: {id}")
            }
            let dir = self.fetch(&mut entry, &self.home, limit)?;
            todo.extend(deps(&entry)?);
            entry["dir"] = json!(dir.path().file_name().unwrap().to_string_lossy());
            state.installed.insert(id, entry);
            staged.push(dir);
        }
        if let Some(pins) = pins {
            let wanted: Vec<String> = serde_json::from_value(pins["requested"].clone())?;
            for name in wanted {
                ensure!(state.installed.contains_key(&name), "bad lock");
                state.requested.insert(name);
            }
        } else if mode == "install" {
            state.requested.extend(roots)
        }
        check_set(&state.installed, true)?;
        limit.check()?;
        let count = staged.len();
        for dir in staged {
            let _ = dir.keep();
        }
        Ok(json!({
            "changed": count,
            "installed": state.installed.keys().collect::<Vec<_>>(),
            "requested": state.requested
        }))
    }
    pub(crate) fn fetch(
        &self,
        entry: &mut Value,
        root: &Path,
        limit: &Limit,
    ) -> Result<tempfile::TempDir> {
        let id = s(entry, "id")?.to_owned();
        ensure!(
            !self.offline || entry["network"] != true,
            "network package denied"
        );
        let mut file = NamedTempFile::new_in(root)?;
        self.download(s(entry, "url")?, file.as_file_mut(), 512 << 20, limit)?;
        ensure!(
            sha(file.path(), limit)? == entry["sha256"],
            "checksum mismatch: {id}"
        );
        let dir = tempfile::Builder::new().prefix("pkg-").tempdir_in(root)?;
        let manifest = read_zip(file.path(), dir.path())?;
        for key in [
            "operations",
            "entry",
            "version",
            "dependencies",
            "network",
            "engines",
            "platforms",
            "runtime",
            "protocol",
            "license",
        ] {
            ensure!(
                manifest.get(key).is_some() && manifest[key] == entry[key],
                "missing or mismatched field: {key}"
            );
        }
        for (key, val) in manifest.as_object().unwrap() {
            ensure!(&entry[key] == val, "manifest differs from registry: {key}")
        }
        ensure!(manifest["id"] == id, "wrong package");
        let path = executable(dir.path(), &manifest);
        #[cfg(unix)]
        if manifest["entry"] == "worker" {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;
        }
        entry["payloadSha256"] = json!(sha(&path, limit)?);
        self.check_payload(entry, &path, limit)?;
        Ok(dir)
    }
    pub fn payload(&self, v: &Value) -> Result<PathBuf> {
        Ok(executable(&self.home.join(s(v, "dir")?), v))
    }
}
