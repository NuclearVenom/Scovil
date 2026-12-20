use anyhow::{Context, Result, ensure};
use clap::Parser;
use scovil_core::{
    Limit,
    packages::{platform, sha, validate},
    s,
};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::{self, Write},
    path::PathBuf,
};
use zip::{ZipWriter, write::SimpleFileOptions};

/// Assemble a target-specific offline registry from built workers.
#[derive(Parser)]
struct Args {
    #[arg(long, default_value = "dist/registry")]
    out: PathBuf,
    #[arg(long)]
    notices: Option<PathBuf>,
    #[arg(long)]
    base_url: Option<String>,
    #[arg(default_values=["images","pdf","media","data","archives","utilities"])]
    packages: Vec<String>,
}
fn main() -> Result<()> {
    let args = Args::parse();
    let bin = std::env::current_exe()?.parent().unwrap().to_path_buf();
    fs::create_dir_all(&args.out)?;
    let mut entries = Vec::new();
    let target = platform();
    for id in args.packages {
        ensure!(
            id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'),
            "invalid package name"
        );
        let dir = PathBuf::from("packages").join(&id);
        let mut manifest: Value = serde_json::from_slice(&fs::read(dir.join("manifest.json"))?)?;
        validate(&manifest)?;
        ensure!(s(&manifest, "id")? == id, "id differs from path");
        let js = manifest["entry"] == "js";
        let worker = if js {
            dir.join("worker.js")
        } else {
            bin.join(format!("{id}{}", std::env::consts::EXE_SUFFIX))
        };
        let filename = format!("{}-{}-{target}.zip", id, s(&manifest, "version")?);
        let path = args.out.join(&filename);
        let mut zip = ZipWriter::new(File::create(&path)?);
        let mut size = 0;
        let opts = SimpleFileOptions::default();
        let mut files = vec![
            ("manifest.json", dir.join("manifest.json")),
            ("LICENSE", PathBuf::from("LICENSE")),
            (
                if js {
                    "worker.js"
                } else if cfg!(windows) {
                    "worker.exe"
                } else {
                    "worker"
                },
                worker,
            ),
        ];
        if let Some(notice) = &args.notices {
            files.push(("THIRD-PARTY.txt", notice.clone()))
        }
        for (name, source) in files {
            zip.start_file(name, opts)?;
            size += io::copy(
                &mut File::open(&source).with_context(|| format!("open {}", source.display()))?,
                &mut zip,
            )?;
        }
        zip.finish()?.flush()?;
        manifest["target"] = json!(target);
        manifest["sha256"] = json!(sha(&path, &Limit::new(60000))?);
        manifest["signature"] = Value::Null;
        manifest["downloadBytes"] = json!(path.metadata()?.len());
        manifest["installedBytes"] = json!(size);
        manifest["url"] = json!(match &args.base_url {
            Some(base) => format!("{}/{}", base.trim_end_matches('/'), filename),
            None => filename,
        });
        entries.push(manifest);
    }
    fs::write(
        args.out.join("index.json"),
        serde_json::to_vec_pretty(&json!({"schema":1,"packages":entries}))?,
    )?;
    Ok(())
}
