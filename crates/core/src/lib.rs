mod extra;
mod files;
pub mod js;
mod native;
pub mod packages;
mod process;
use anyhow::{Context, Result, anyhow, bail, ensure};
use packages::*;
use serde_json::{Value, json};
use std::{
    fs,
    io::{IsTerminal, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

pub fn builtin() -> &'static Value {
    static CORE: OnceLock<Value> = OnceLock::new();
    CORE.get_or_init(|| {
        serde_json::from_str(include_str!("../../../packages/core/manifest.json")).unwrap()
    })
}
fn known() -> &'static Vec<Value> {
    static INDEX: OnceLock<Vec<Value>> = OnceLock::new();
    INDEX.get_or_init(|| {
        [
            include_str!("../../../packages/images/manifest.json"),
            include_str!("../../../packages/pdf/manifest.json"),
            include_str!("../../../packages/media/manifest.json"),
            include_str!("../../../packages/archives/manifest.json"),
            include_str!("../../../packages/data/manifest.json"),
            include_str!("../../../packages/utilities/manifest.json"),
        ]
        .into_iter()
        .map(|text| serde_json::from_str(text).unwrap())
        .collect()
    })
}
pub fn s<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    v[k].as_str()
        .with_context(|| format!("expected string {k}"))
}
#[derive(Clone)]
pub struct Limit {
    end: Instant,
    cancel: Arc<AtomicBool>,
    calls: Arc<AtomicUsize>,
}
impl Limit {
    pub fn new(ms: u64) -> Self {
        Self {
            end: Instant::now() + Duration::from_millis(ms.min(86400000)),
            cancel: Arc::default(),
            calls: Arc::default(),
        }
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed)
    }
    pub fn remaining(&self) -> Duration {
        self.end.saturating_duration_since(Instant::now())
    }
    pub fn check(&self) -> Result<()> {
        ensure!(!self.cancel.load(Ordering::Relaxed), "cancelled");
        ensure!(!self.remaining().is_zero(), "deadline exceeded");
        Ok(())
    }
    pub fn on_interrupt(&self) -> Result<()> {
        let flag = self.clone();
        ctrlc::set_handler(move || flag.cancel())?;
        Ok(())
    }
}
#[derive(Clone)]
pub struct Runtime {
    pub home: PathBuf,
    pub workspace: Option<PathBuf>,
    pub offline: bool,
    pub auto: bool,
    pub ask: bool,
    pub timeout: u64,
    pub memory: usize,
}
pub fn error(err: anyhow::Error) -> Value {
    let message = format!("{err:#}");
    if let Ok(v) = serde_json::from_str::<Value>(&message)
        && v.get("code").is_some()
    {
        return v;
    }
    let code = match message.as_str() {
        "cancelled" => "cancelled",
        "deadline exceeded" => "timeout",
        _ => "execution_error",
    };
    json!({"code":code,"message":message})
}
fn matches_type(v: &Value, t: &str) -> bool {
    match t {
        "string" => v.is_string(),
        "integer" => v.is_i64() || v.is_u64(),
        "number" => v.is_number(),
        "array" => v.is_array(),
        "boolean" => v.is_boolean(),
        "object" => v.is_object(),
        _ => false,
    }
}
fn validate_fields(schema: &Value, v: &Value) -> Result<()> {
    for k in schema["required"].as_array().context("invalid schema")? {
        ensure!(
            v.get(k.as_str().context("bad key")?).is_some(),
            "missing {k}"
        );
    }
    for (k, x) in v.as_object().context("object expected")? {
        let spec = &schema["properties"][k];
        if spec.is_null() && schema["additionalProperties"] != false {
            continue;
        }
        ensure!(
            matches_type(
                x,
                s(spec, "type").with_context(|| format!("unknown field {k}"))?
            ),
            "wrong type for {k}"
        );
        if let Some(items) = x.as_array()
            && let Some(t) = spec["items"]["type"].as_str()
        {
            ensure!(items.iter().all(|a| matches_type(a, t)), "invalid array")
        }
    }
    Ok(())
}
pub fn ask(msg: &str) -> bool {
    if !std::io::stdin().is_terminal() {
        return false;
    }
    eprint!("{msg} [y/N] ");
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).is_ok() && matches!(line.trim(), "y" | "Y" | "yes")
}
impl Runtime {
    pub fn resolve(&self, name: &str, output: bool) -> Result<PathBuf> {
        ensure!(!name.is_empty(), "empty path");
        let path = if let Some(root) = &self.workspace {
            root.join(name)
        } else {
            std::env::current_dir()?.join(name)
        };
        let path = if output {
            let file = path.file_name().context("filename required")?;
            ensure!(!file.to_string_lossy().contains(':'), "invalid filename");
            path.parent().context("parent")?.canonicalize()?.join(file)
        } else {
            path.canonicalize()?
        };
        if let Some(root) = &self.workspace {
            ensure!(
                path.starts_with(root) && !path.starts_with(&self.home),
                "outside workspace or protected state"
            )
        }
        if !output {
            ensure!(
                path.is_dir() || path.is_file(),
                "not a regular file or directory"
            )
        }
        Ok(path)
    }
    pub fn tools(&self) -> Result<Vec<Value>> {
        let st = self.state()?;
        let mut result = vec![];
        for (pkg, installed) in std::iter::once((builtin(), true))
            .chain(st.installed.values().map(|v| (v, true)))
            .chain(
                st.catalog
                    .iter()
                    .filter(|(k, _)| !st.installed.contains_key(*k))
                    .map(|(_, v)| (v, false)),
            )
            .chain(
                known()
                    .iter()
                    .filter(|v| {
                        let id = v["id"].as_str().unwrap();
                        !st.installed.contains_key(id) && !st.catalog.contains_key(id)
                    })
                    .map(|v| (v, false)),
            )
        {
            let available = installed
                && (pkg["entry"] == "builtin"
                    || self.payload(pkg)?.is_file() && engines_present(pkg))
                && !(self.offline && pkg["network"] == true);
            for mut op in pkg["operations"]
                .as_array()
                .context("bad operations")?
                .iter()
                .cloned()
            {
                let props = &op["inputSchema"]["properties"];
                let read = ["input", "inputs", "root"]
                    .iter()
                    .any(|k| props.get(k).is_some());
                let change = files::mutation(s(&op, "id")?);
                let write =
                    change || props.get("output").is_some() || props.get("directory").is_some();
                let render = op["id"] == "pdf.render";
                let ready = !render
                    || std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).any(
                        |p| {
                            p.join(format!("pdftoppm{}", std::env::consts::EXE_SUFFIX))
                                .is_file()
                        },
                    );
                op["package"] = pkg["id"].clone();
                op["available"] = json!(available && ready);
                op["platforms"] = pkg["platforms"].clone();
                op["engines"] = if render {
                    json!(["pdftoppm"])
                } else {
                    pkg["engines"].clone()
                };
                op["resources"] = pkg["resources"].clone();
                op["capabilities"] = json!({"read":read,"write":write,"process":pkg["entry"]=="worker","network":pkg["network"]});
                op["inputVersion"] = json!(1);
                op["outputVersion"] = json!(1);
                op["cancellation"] = json!(true);
                op["progress"] = json!("lifecycle");
                op["dryRun"] = json!(change);
                if !installed {
                    op["missing"] = json!({"code":"missing_package","operation":op["id"],"package":pkg["id"],"source":pkg["source"],"downloadBytes":pkg["downloadBytes"],"installedBytes":pkg["installedBytes"],"installable":pkg["url"].as_str().is_some_and(|url|!self.offline||Path::new(url).is_absolute())&&engines_present(pkg)&&(!self.offline||pkg["network"]!=true),"command":format!("scovil package install {}",s(pkg,"id")?)});
                }
                if !ready {
                    op["reason"] = json!("Install Poppler pdftoppm on PATH");
                    if !installed {
                        op["missing"]["installable"] = json!(false);
                        op["missing"]["engine"] = json!("pdftoppm");
                    }
                }
                result.push(op);
            }
        }
        Ok(result)
    }
    pub fn doctor(&self) -> Result<Value> {
        let st = self.state()?;
        let mut packages = json!({});
        for (id, v) in st.installed {
            packages[id] = match self.health(&v, &self.payload(&v)?, &Limit::new(self.timeout)) {
                Ok(()) => json!({"healthy":true}),
                Err(e) => json!({"healthy":false,"error":error(e)}),
            }
        }
        Ok(
            json!({"platform":platform(),"home":self.home,"offline":self.offline,"workspace":self.workspace,"packages":packages}),
        )
    }
    pub fn invoke(&self, id: &str, mut a: Value, limit: &Limit) -> Result<Value> {
        limit.check()?;
        ensure!(
            limit.calls.fetch_add(1, Ordering::Relaxed) < 1000,
            "host call limit"
        );
        // Native calls should not touch disk or probe unrelated optional engines.
        let tool = if let Some(spec) = builtin()["operations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["id"] == id)
        {
            let mut tool = spec.clone();
            tool["package"] = json!("core");
            tool["available"] = json!(true);
            tool
        } else {
            self.tools()?
                .into_iter()
                .find(|x| x["id"] == id)
                .with_context(|| format!("unknown operation {id}"))?
        };
        validate_fields(&tool["inputSchema"], &a)?;
        let pkg = s(&tool, "package")?;
        if let Some(missing) = tool.get("missing") {
            if missing["installable"] != true
                || !(self.auto
                    || (self.ask
                        && ask(&format!(
                            "Install {pkg} from {} ({} bytes)?",
                            missing["source"], missing["downloadBytes"]
                        ))))
            {
                bail!("{missing}")
            }
            self.install(&[pkg.to_owned()], None, None, "install", limit)?;
        } else {
            ensure!(
                tool["available"] == true,
                "{}",
                tool["reason"]
                    .as_str()
                    .unwrap_or("unavailable, run package doctor")
            )
        }
        for key in ["input", "root", "overlay"] {
            if let Some(p) = a[key].as_str() {
                let path = self.resolve(p, false)?;
                ensure!(key == "root" || path.is_file(), "file required");
                a[key] = json!(path)
            }
        }
        if let Some(inputs) = a.get_mut("inputs").and_then(Value::as_array_mut) {
            ensure!(
                !inputs.is_empty() && inputs.len() <= 10000,
                "expected 1 to 10000 inputs"
            );
            for item in inputs {
                let name = item.as_str().context("path")?;
                if files::mutation(id) || id == "archive.create" {
                    let raw = self.resolve(name, true)?;
                    ensure!(!raw.symlink_metadata()?.is_symlink(), "links not allowed");
                }
                let p = self.resolve(name, false)?;
                ensure!(p.is_file() || id == "archive.create", "file required");
                *item = json!(p)
            }
        }
        if files::mutation(id) {
            if let Some(name) = a["destination"].as_str() {
                let dest = self.resolve(name, false)?;
                ensure!(dest.is_dir(), "destination must be an existing folder");
                a["destination"] = json!(dest);
            }
            let result = files::change(id, &a, limit)?;
            validate_fields(&tool["outputSchema"], &result)?;
            return Ok(result);
        }
        let directory = if let Some(name) = a["directory"].as_str() {
            let dest = self.resolve(name, true)?;
            ensure!(
                dest.symlink_metadata().is_err(),
                "output directory already exists"
            );
            let staging = tempfile::tempdir_in(dest.parent().context("output parent")?)?;
            a["directory"] = json!(staging.path());
            Some((staging, dest))
        } else {
            None
        };
        let overwrite = a["overwrite"] == true;
        let output = if let Some(p) = a["output"].as_str() {
            let dest = self.resolve(p, true)?;
            if id == "archive.create" {
                for src in a["inputs"].as_array().context("inputs")? {
                    let root = Path::new(src.as_str().context("path")?);
                    ensure!(
                        !(dest.starts_with(root) || root.is_dir() && self.home.starts_with(root)),
                        "archive output and state must stay outside input folders"
                    );
                }
            }
            ensure!(
                overwrite || dest.symlink_metadata().is_err(),
                "output exists, set overwrite to true"
            );
            let ext = dest.extension().and_then(|x| x.to_str()).unwrap_or("tmp");
            let file = tempfile::Builder::new()
                .suffix(&format!(".{ext}"))
                .tempfile_in(dest.parent().unwrap())?;
            a["output"] = json!(file.path());
            Some((file, dest))
        } else {
            None
        };
        let mut result = if pkg == "core" {
            native::invoke(id, &a, limit)?
        } else {
            let state = self.state()?;
            let v = state.installed.get(pkg).context("package removed")?;
            ensure!(!self.offline || v["network"] != true, "network denied");
            let exe = self.payload(v)?;
            ensure!(
                sha(&exe, limit)? == v["payloadSha256"],
                "payload changed, run package repair {pkg}"
            );
            if v["entry"] == "js" {
                js::package(self, &fs::read_to_string(exe)?, id, a, limit)?
            } else {
                process::run_worker(&exe, id, &a, limit)?
            }
        };
        limit.check()?;
        ensure!(result.is_object(), "expected result object");
        if let Some((staging, dest)) = directory {
            result["directory"] = json!(dest);
            validate_fields(&tool["outputSchema"], &result)?;
            ensure!(!dest.try_exists()?, "destination appeared during execution");
            fs::rename(staging.path(), &dest)?;
            return Ok(result);
        }
        if let Some((file, dest)) = output {
            let bytes = file.as_file().metadata()?.len();
            ensure!(
                bytes > 0 || matches!(id, "text.write" | "fs.copy" | "archive.extract"),
                "empty output"
            );
            result["output"] = json!(dest);
            result["bytes"] = json!(bytes);
            validate_fields(&tool["outputSchema"], &result)?;
            if overwrite {
                file.persist(dest)?;
            } else {
                file.persist_noclobber(dest)?;
            }
        } else {
            validate_fields(&tool["outputSchema"], &result)?
        }
        Ok(result)
    }
    pub fn bounded(&self, result: Value) -> Result<Value> {
        let bytes = serde_json::to_vec(&result)?;
        if bytes.len() < 512 * 1024 {
            return Ok(result);
        }
        let dir = self.home.join("artifacts");
        fs::create_dir_all(&dir)?;
        let mut f = tempfile::Builder::new().suffix(".json").tempfile_in(dir)?;
        f.write_all(&bytes)?;
        Ok(json!({"artifact":f.keep()?.1,"bytes":bytes.len(),"type":"application/json"}))
    }
}
