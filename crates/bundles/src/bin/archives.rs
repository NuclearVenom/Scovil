use anyhow::{Context, Result, ensure};
use scovil_worker::*;
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{self, Read},
    path::Path,
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};
fn main() {
    serve(run)
}
fn safe(name: &str) -> Result<()> {
    ensure!(
        name.len() <= 4096 && name.split('/').count() <= 128,
        "member path too long"
    );
    for part in name.strip_suffix('/').unwrap_or(name).split('/') {
        let stem = part.split('.').next().unwrap().trim().to_uppercase();
        ensure!(
            !part.is_empty()
                && !part.ends_with(['.', ' '])
                && !part.contains(['\\', ':', '\0'])
                && !matches!(
                    stem.as_str(),
                    "CON" | "NUL" | "PRN" | "AUX" | "CONIN$" | "CONOUT$"
                )
                && !(stem.chars().count() == 4
                    && (stem.starts_with("COM") || stem.starts_with("LPT"))),
            "unsafe ZIP path: {name}"
        );
    }
    Ok(())
}
fn add(
    zip: &mut ZipWriter<File>,
    path: &Path,
    name: String,
    names: &mut BTreeSet<String>,
    total: &mut u64,
) -> Result<()> {
    safe(&name)?;
    ensure!(
        names.len() < 10000 && names.insert(name.clone()),
        "duplicate ZIP path or too many entries"
    );
    let meta = path.symlink_metadata()?;
    let opts = SimpleFileOptions::default();
    if meta.is_dir() {
        zip.add_directory(format!("{name}/"), opts)?;
        for item in path.read_dir()? {
            let item = item?;
            let child = item.file_name();
            add(
                zip,
                &item.path(),
                format!("{name}/{}", child.to_str().context("non-UTF8 path")?),
                names,
                total,
            )?;
        }
    } else {
        ensure!(meta.is_file(), "symlinks and special files unsupported");
        zip.start_file(name, opts)?;
        *total += io::copy(&mut File::open(path)?.take((512 << 20) + 1 - *total), zip)?;
        ensure!(*total <= 512 << 20, "expanded archive over 512 MiB");
    }
    Ok(())
}
fn run(op: &str, a: &Value) -> Result<Value> {
    if op == "archive.create" {
        let mut zip = ZipWriter::new(File::create(field(a, "output")?)?);
        let mut entries = BTreeSet::new();
        let mut total = 0;
        for item in a["inputs"].as_array().context("inputs")? {
            let path = Path::new(item.as_str().context("input")?);
            let name = path
                .file_name()
                .and_then(|x| x.to_str())
                .context("invalid name")?;
            add(&mut zip, path, name.into(), &mut entries, &mut total)?;
        }
        zip.finish()?;
        return Ok(json!({"entries":entries}));
    }
    let mut zip = ZipArchive::new(File::open(field(a, "input")?)?)?;
    ensure!(zip.len() <= 10000, "too many entries");
    if op == "archive.list" {
        return Ok(json!({"entries":zip.file_names().collect::<Result<Vec<_>,_>>()?}));
    }
    if op == "archive.extract-all" {
        let root = Path::new(field(a, "directory")?);
        let mut files = vec![];
        let mut remaining = 512u64 << 20;
        for i in 0..zip.len() {
            let file = zip.by_index(i)?;
            let name = file.name()?.into_owned();
            safe(&name)?;
            ensure!(
                !file.is_symlink() && file.enclosed_name().is_some() && file.size() <= remaining,
                "unsafe ZIP member"
            );
            let out = root.join(&name);
            if file.is_dir() {
                fs::create_dir_all(out)?;
                continue;
            }
            ensure!(file.is_file(), "unsupported ZIP member");
            fs::create_dir_all(out.parent().context("parent")?)?;
            let n = io::copy(&mut file.take(remaining + 1), &mut File::create_new(out)?)?;
            remaining = remaining.checked_sub(n).context("expanded size limit")?;
            files.push(name)
        }
        return Ok(json!({"files":files}));
    }
    ensure!(op == "archive.extract", "unknown operation");
    let file = zip.by_name(field(a, "entry")?)?;
    let limit = 256 << 20;
    ensure!(
        file.enclosed_name().is_some()
            && file.is_file()
            && !file.is_symlink()
            && file.size() <= limit,
        "unsafe ZIP member"
    );
    let mut out = File::create(field(a, "output")?)?;
    ensure!(
        io::copy(&mut file.take(limit + 1), &mut out)? <= limit,
        "member too large"
    );
    Ok(json!({}))
}
