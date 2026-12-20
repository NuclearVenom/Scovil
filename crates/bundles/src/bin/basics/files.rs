use crate::*;
pub fn mutation(id: &str) -> bool {
    matches!(id, "fs.move" | "fs.rename" | "fs.organize" | "fs.delete")
}
fn basename(name: &str) -> Result<()> {
    ensure!(
        !name.is_empty() && !name.contains(['\\', '/', ':', '\0']) && !name.ends_with(['.', ' ']),
        "invalid filename"
    );
    Ok(())
}
pub fn change(id: &str, a: &Value, limit: &Limit) -> Result<Value> {
    let files = a["inputs"].as_array().context("inputs")?;
    let preview = a["dryRun"] == true;
    if id == "fs.delete" {
        ensure!(
            preview || a["confirm"] == true,
            "permanent deletion requires --confirm"
        )
    }
    if id == "fs.rename" {
        ensure!(
            a.get("name").is_some() ^ a.get("prefix").is_some(),
            "choose --name for one file or --prefix for a batch"
        );
        if let Some(name) = a["name"].as_str() {
            ensure!(files.len() == 1, "--name requires one file");
            basename(name)?
        }
        if let Some(prefix) = a["prefix"].as_str() {
            ensure!(!prefix.contains(['\\', '/', ':', '\0']), "invalid prefix")
        }
    }
    let mut results = vec![];
    for (i, item) in files.iter().enumerate() {
        let src = Path::new(item.as_str().context("filename")?);
        let result = (|| -> Result<Value> {
            limit.check()?;
            if id == "fs.delete" {
                if !preview {
                    fs::remove_file(src)?
                }
                return Ok(Value::Null);
            }
            let ext = src.extension().unwrap_or_default().to_string_lossy();
            let dest = if id == "fs.rename" {
                let name = if let Some(name) = a["name"].as_str() {
                    name.into()
                } else {
                    let suffix = if ext.is_empty() {
                        String::new()
                    } else {
                        format!(".{ext}")
                    };
                    format!("{}{:03}{suffix}", s(a, "prefix")?, i + 1)
                };
                basename(&name)?;
                src.with_file_name(name)
            } else {
                let mut dir = PathBuf::from(s(a, "destination")?);
                if id == "fs.organize" {
                    let group = if ext.is_empty() {
                        "no-extension".into()
                    } else {
                        ext.to_lowercase()
                    };
                    basename(&group)?;
                    dir.push(group);
                    if dir.symlink_metadata().is_ok() {
                        ensure!(dir.symlink_metadata()?.is_dir(), "invalid group folder")
                    } else if !preview {
                        fs::create_dir(&dir)?
                    }
                }
                dir.join(src.file_name().context("basename")?)
            };
            ensure!(dest.symlink_metadata().is_err(), "destination exists");
            if !preview {
                // Linking fails atomically on collisions, including on Unix.
                fs::hard_link(src, &dest)?;
                fs::remove_file(src)
                    .with_context(|| format!("both names remain, created {}", dest.display()))?;
            }
            Ok(json!(dest))
        })();
        results.push(match result{
            Ok(destination)=>json!({"input":src,"destination":destination,"status":if preview{"planned"}else{"complete"}}),
            Err(e)=>json!({"input":src,"status":"failed","error":format!("{e:#}")})
        });
    }
    let failed = results.iter().filter(|v| v["status"] == "failed").count();
    Ok(json!({"results":results,"failed":failed}))
}
