mod everyday;
mod mcp;
mod protocol;
use anyhow::{Context, Result, bail, ensure};
use clap::{Parser, Subcommand};
use scovil_core::{
    Limit, Runtime, ask, error, js,
    manager::{Mode, PRIMARY},
    packages::*,
};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{self, BufRead},
    path::PathBuf,
};

#[derive(Parser)]
#[command(
    name = "scovil",
    author,
    version,
    about = "Run local tools, scripts and agent services",
    after_help = "Everyday commands: scovil pdf merge a.pdf b.pdf -o book.pdf\n                   scovil image compress photo.jpg --size 100kb\nGroups: pdf, image, archive, media, video, audio, files. Try scovil pdf --help.\nJSON: scovil text.count '{\"text\":\"hello world\"}'"
)]
struct Args {
    #[arg(long, global = true)]
    json: bool,
    #[arg(long, global = true)]
    portable: bool,
    #[arg(long, global = true)]
    offline: bool,
    #[arg(long, global = true)]
    auto_install: bool,
    #[arg(long, global = true)]
    workspace: Option<PathBuf>,
    #[arg(long, global = true, default_value_t = 120000)]
    timeout_ms: u64,
    #[arg(long, global = true, default_value_t = 64)]
    memory_mib: usize,
    #[command(subcommand)]
    cmd: Cmd,
}
#[derive(Subcommand)]
enum Cmd {
    /// Print the active mode and package selections.
    Status,
    /// List or permanently install the primary Air packages.
    Primary {
        #[command(subcommand)]
        cmd: Primary,
    },
    /// Select Core (install everything) or Air (keep existing packages).
    Init {
        #[arg(long,value_parser=["core","air"],conflicts_with_all=["profile","interactive"])]
        mode: Option<String>,
        #[arg(long)]
        profile: Option<String>,
        #[arg(long)]
        interactive: bool,
        #[arg(long)]
        yes: bool,
    },
    Capabilities,
    Doctor,
    Tools {
        #[command(subcommand)]
        cmd: Tool,
    },
    Registry {
        #[command(subcommand)]
        cmd: Registry,
    },
    Package {
        #[command(subcommand)]
        cmd: Package,
    },
    #[command(name = "self")]
    Core {
        #[command(subcommand)]
        cmd: Core,
    },
    Run {
        script: PathBuf,
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    Eval {
        code: String,
    },
    Repl,
    Serve {
        #[arg(long, required = true)]
        stdio: bool,
    },
    Mcp {
        #[command(subcommand)]
        cmd: Mcp,
    },
    Invoke {
        operation: String,
        #[arg(default_value = "{}")]
        input: String,
    },
    #[command(external_subcommand)]
    Direct(Vec<String>),
}
#[derive(Subcommand)]
enum Primary {
    List,
    Install,
}
#[derive(Subcommand)]
enum Mcp {
    Serve,
}
#[derive(Subcommand)]
enum Core {
    Update {
        #[arg(long)]
        from: String,
        #[arg(long)]
        sha256: String,
    },
}
#[derive(Subcommand)]
enum Tool {
    Search { query: String },
    Describe { operation: String },
}
#[derive(Subcommand)]
enum Registry {
    List,
    Add { name: String, url: String },
    Remove { name: String },
    Refresh,
}
#[derive(Subcommand)]
enum Package {
    List,
    Search {
        query: String,
    },
    Info {
        name: String,
    },
    Doctor,
    ExportLock,
    Install {
        names: Vec<String>,
        #[arg(long, conflicts_with = "lock")]
        from: Option<PathBuf>,
        #[arg(long)]
        lock: Option<PathBuf>,
    },
    Remove {
        #[arg(required = true)]
        names: Vec<String>,
    },
    Update {
        #[arg(required_unless_present = "all")]
        names: Vec<String>,
        #[arg(long, conflicts_with = "names")]
        all: bool,
    },
    Repair {
        name: String,
    },
    Rollback,
}
fn main() {
    let args = Args::parse();
    let compact = args.json;
    match start(args) {
        Ok(Some(v)) => {
            if compact {
                println!("{v}")
            } else {
                println!("{}", serde_json::to_string_pretty(&v).unwrap())
            }
            if v["failed"].as_u64().unwrap_or_default() > 0 && v["results"].is_array() {
                std::process::exit(2)
            }
        }
        Ok(None) => {}
        Err(e) => {
            eprintln!("{}", json!({"error":error(e)}));
            std::process::exit(1)
        }
    }
}
fn start(args: Args) -> Result<Option<Value>> {
    let bin = env::current_exe()?.parent().unwrap().to_owned();
    let home = if args.portable || bin.join("portable.flag").exists() {
        bin.join(".scovil")
    } else if let Some(root) = env::var_os("SCOVIL_HOME") {
        root.into()
    } else if cfg!(windows) {
        PathBuf::from(env::var_os("LOCALAPPDATA").context("LOCALAPPDATA")?).join("Scovil")
    } else {
        env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".local/share")
            })
            .join("scovil")
    };
    let server = matches!(args.cmd, Cmd::Serve { .. } | Cmd::Mcp { .. });
    let workspace = args.workspace.map(|p| p.canonicalize()).transpose()?;
    if server || workspace.is_some() {
        fs::create_dir_all(&home)?;
    }
    let rt = Runtime {
        home: home
            .canonicalize()
            .ok()
            .or_else(|| Some(home.parent()?.canonicalize().ok()?.join(home.file_name()?)))
            .unwrap_or(std::path::absolute(home)?),
        workspace,
        offline: args.offline,
        auto: args.auto_install,
        manager: Default::default(),
        timeout: args.timeout_ms,
        memory: args.memory_mib.clamp(8, 1024) << 20,
    };
    let limit = Limit::new(rt.timeout);
    if !server {
        limit.on_interrupt()?;
    }
    Ok(Some(match args.cmd {
        Cmd::Serve { .. } => {
            protocol::run(rt)?;
            return Ok(None);
        }
        Cmd::Mcp { .. } => {
            mcp::run(rt)?;
            return Ok(None);
        }
        Cmd::Capabilities => {
            json!({"mode":rt.state()?.mode,"protocol":1,"platform":platform(),"operations":rt.tools()?})
        }
        Cmd::Doctor => rt.doctor()?,
        Cmd::Tools { cmd } => match cmd {
            Tool::Search { query } => json!(
                rt.tools()?
                    .into_iter()
                    .filter(|t| format!("{} {}", t["id"], t["description"])
                        .to_lowercase()
                        .contains(&query.to_lowercase()))
                    .collect::<Vec<_>>()
            ),
            Tool::Describe { operation } => rt
                .tools()?
                .into_iter()
                .find(|v| v["id"] == operation)
                .context("unknown tool")?,
        },
        Cmd::Run { script, args } => js::execute(
            &rt,
            &fs::read_to_string(&script)?,
            &script.to_string_lossy(),
            json!(args),
            &limit,
            false,
        )?,
        Cmd::Eval { code } => js::execute(&rt, &code, "eval", json!([]), &limit, false)?,
        Cmd::Repl => {
            eprintln!("One expression or async function body per line. Ctrl+D / Ctrl+Z to exit.");
            for line in io::stdin().lock().lines() {
                match js::execute(
                    &rt.task(),
                    &line?,
                    "repl",
                    json!([]),
                    &Limit::new(rt.timeout),
                    false,
                ) {
                    Ok(v) => println!("{v}"),
                    Err(e) => eprintln!("{}", error(e)),
                }
            }
            return Ok(None);
        }
        Cmd::Invoke { operation, input } => {
            rt.invoke(&operation, serde_json::from_str(&input)?, &limit)?
        }
        Cmd::Direct(parts) => {
            let mut p = parts.as_slice();
            if p.last().is_some_and(|s| s == "--json") {
                p = &p[..p.len() - 1]
            }
            if !p[0].contains('.') {
                return everyday::execute(&rt, &limit, p).map(Some);
            }
            ensure!(p.len() <= 2, "expected operation and one JSON object");
            rt.invoke(
                &p[0],
                serde_json::from_str(p.get(1).map_or("{}", String::as_str))?,
                &limit,
            )?
        }
        Cmd::Registry { cmd } => match cmd {
            Registry::List => json!(rt.state()?.registries),
            Registry::Add { name, url } => rt.registry(Some((name, url)), None)?,
            Registry::Refresh => rt.registry(None, None)?,
            Registry::Remove { name } => rt.registry(None, Some(name))?,
        },
        Cmd::Package { cmd } => packages(&rt, cmd, &limit)?,
        Cmd::Status => {
            let st = rt.state()?;
            json!({"mode":st.mode,"home":rt.home,"installed":st.installed.keys().collect::<Vec<_>>(),"primary":PRIMARY,"offline":rt.offline||st.mode==Mode::Core})
        }
        Cmd::Primary { cmd } => match cmd {
            Primary::List => json!(PRIMARY),
            Primary::Install => {
                let st = rt.state()?;
                ensure!(st.mode == Mode::Air, "primary installation is for Air");
                let names = PRIMARY.iter().map(|s| s.to_string()).collect::<Vec<_>>();
                if names.is_empty() {
                    json!({"changed":0,"primary":PRIMARY})
                } else {
                    rt.install(&names, None, None, "install", &limit)?
                }
            }
        },
        Cmd::Init {
            mode: Some(mode), ..
        } => rt.set_mode(
            if mode == "core" {
                Mode::Core
            } else {
                Mode::Air
            },
            &limit,
        )?,
        Cmd::Init {
            mode: None,
            profile,
            interactive,
            yes,
        } => {
            rt.commit(|_| Ok(()))?;
            let mut profile = profile.unwrap_or_else(|| "minimal".into());
            if interactive {
                eprintln!(
                    "Choose minimal, documents, media, office, developer, agent, full or comma-separated package names"
                );
                let mut line = String::new();
                io::stdin().read_line(&mut line)?;
                if !line.trim().is_empty() {
                    profile = line.trim().to_owned()
                }
            }
            let state = rt.state()?;
            let selected = match profile.as_str() {
                "minimal" => "",
                "documents" => "pdf,images",
                "media" => "images,media",
                "office" => "data,pdf",
                "developer" => "archives,data",
                "agent" => "utilities",
                "full" => "*",
                other if interactive => other,
                _ => bail!("unknown profile"),
            };
            let names: Vec<String> = if selected == "*" {
                state.catalog.keys().cloned().collect()
            } else {
                selected
                    .split(',')
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .collect()
            };
            let mut plan = json!({"mode":state.mode,"home":rt.home,"packages":names,"downloadBytes":0,"installedBytes":0});
            for name in &names {
                let v = state
                    .catalog
                    .get(name)
                    .with_context(|| format!("missing package {name}, add a registry"))?;
                for key in ["downloadBytes", "installedBytes"] {
                    plan[key] =
                        json!(plan[key].as_u64().unwrap() + v[key].as_u64().context("size")?)
                }
            }
            if !names.is_empty() {
                eprintln!("{plan}");
                if yes || interactive && ask("Install these packages?") {
                    plan["result"] = rt.install(&names, None, None, "install", &limit)?
                }
            }
            plan
        }
        Cmd::Core {
            cmd: Core::Update { from, sha256 },
        } => {
            let src = if from.starts_with("https://") {
                from
            } else {
                fs::canonicalize(from)?.to_string_lossy().into_owned()
            };
            let dir = bin.join("scovil-update");
            fs::create_dir_all(&dir)?;
            let dest = dir.join(env::current_exe()?.file_name().unwrap());
            let mut f = fs::File::create(&dest)?;
            rt.download(&src, &mut f, 256 << 20, &limit)?;
            drop(f);
            ensure!(sha(&dest, &limit)? == sha256, "update checksum mismatch");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&dest, fs::Permissions::from_mode(0o755))?;
            }
            let current = env::current_exe()?;
            let old = bin.join("scovil.previous");
            ensure!(!old.exists(), "move scovil.previous before another update");
            fs::rename(&current, &old)?;
            if let Err(e) = fs::rename(&dest, &current) {
                fs::rename(old, current)?;
                return Err(e.into());
            }
            json!({"executable":current,"previous":old})
        }
    }))
}
fn packages(rt: &Runtime, cmd: Package, limit: &Limit) -> Result<Value> {
    let state = rt.state()?;
    Ok(match cmd{
    Package::List=>json!(state.installed.iter().map(|(k,v)|json!({"id":k,"version":v["version"],"source":v["source"],"requested":state.requested.contains(k)})).collect::<Vec<_>>()),
    Package::Info{name}=>state.catalog.get(&name).or_else(||state.installed.get(&name)).context("package not found")?.clone(),
    Package::Search{query}=>json!(state.catalog.values().filter(|v|format!("{} {}",v["id"],v["description"]).to_lowercase().contains(&query.to_lowercase())).collect::<Vec<_>>()),
    Package::Doctor=>rt.doctor()?,
    Package::ExportLock=>json!({"requested":state.requested,"hashes":state.installed.iter().map(|(k,v)|(k.clone(),v["sha256"].clone())).collect::<serde_json::Map<_,_>>()}),
    Package::Install{names,from,lock}=>{
        ensure!(!names.is_empty()||from.is_some()||lock.is_some(),"specify packages, --from or --lock");
        let pins=lock.map(|p|->Result<Value>{Ok(serde_json::from_slice(&fs::read(p)?)?)}).transpose()?;
        rt.install(&names,from.as_deref(),pins.as_ref(),"install",limit)?
    }
    Package::Update{mut names,all}=>{
        rt.registry(None,None)?;
        if all{names=state.installed.keys().cloned().collect()}
        rt.install(&names,None,None,"update",limit)?
    }
    Package::Repair{name}=>rt.install(&[name],None,None,"repair",limit)?,
    Package::Remove{names}=>rt.remove_packages(&names)?,
    Package::Rollback=>rt.commit(|st|{
        let (old,requested)=st.previous.take().context("no previous package set")?;
        for v in old.values(){rt.health(v,&rt.payload(v)?,limit)?}
        st.installed=old;st.requested=requested;
        Ok(json!({"installed":st.installed.keys().collect::<Vec<_>>()}))
    })?
 })
}
