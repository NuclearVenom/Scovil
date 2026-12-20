//! Translate friendly shell syntax to the same input objects used by the API.
use anyhow::{Context, Result, bail, ensure};
use scovil_core::{Limit, Runtime};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

fn bytes(arg: &str) -> Result<u64> {
    let lower = arg.to_ascii_lowercase();
    let split = lower
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(lower.len());
    let (n, unit) = lower.split_at(split);
    let scale = match unit {
        "" | "b" => 1,
        "kb" => 1000,
        "kib" => 1024,
        "mb" => 1_000_000,
        "mib" => 1_048_576,
        _ => bail!("expected bytes, KB, KiB, MB or MiB"),
    };
    n.parse::<u64>()?
        .checked_mul(scale)
        .context("size overflow")
}
fn sibling(first: &str, action: &str, ext: Option<&str>) -> Result<PathBuf> {
    let file = Path::new(first);
    let name = file
        .file_stem()
        .and_then(|n| n.to_str())
        .context("invalid filename")?;
    let suffix = ext.map(|v| format!(".{v}")).unwrap_or_default();
    Ok(file.with_file_name(format!("{name}-{action}{suffix}")))
}
pub fn execute(rt: &Runtime, limit: &Limit, p: &[String]) -> Result<Value> {
    let group = match p[0].as_str() {
        "files" | "file" => "fs",
        "video" | "audio" => "media",
        "photo" => "image",
        g => g,
    };
    let tools = rt.tools()?;
    let verb = p.get(1).map_or("--help", String::as_str);
    if verb == "--help" || verb == "-h" {
        let commands = tools
            .iter()
            .filter(|t| {
                t["id"]
                    .as_str()
                    .is_some_and(|id| id.starts_with(&format!("{group}.")))
            })
            .map(|t| json!({"operation":t["id"],"description":t["description"]}))
            .collect::<Vec<_>>();
        ensure!(!commands.is_empty(), "unknown group {group}");
        return Ok(
            json!({"commands":commands,"usage":"scovil GROUP ACTION INPUT... [-o OUTPUT] [--option value]"}),
        );
    }
    let mut id = match (group, verb) {
        ("pdf", "to-images") => "pdf.render".into(),
        ("pdf", "delete-pages") => "pdf.delete".into(),
        ("pdf", "images-to-pdf") => "pdf.from-images".into(),
        ("fs", "batch-rename") => "fs.rename".into(),
        ("media", "to-mp3") => "media.mp3".into(),
        ("archive", "compress") => "archive.create".into(),
        _ => format!("{group}.{verb}"),
    };
    let mut args = json!({});
    let mut inputs = Vec::new();
    let mut out = None;
    let mut iter = p[2..].iter();
    let mut literal = false;
    let mut help = false;
    while let Some(token) = iter.next() {
        if literal || !token.starts_with('-') {
            inputs.push(token.as_str());
            continue;
        }
        match token.as_str() {
            "--" => {
                literal = true;
                continue;
            }
            "-h" | "--help" => {
                help = true;
                continue;
            }
            "--json" => continue,
            "-o" | "--output" => {
                out = Some(PathBuf::from(iter.next().context("missing output")?));
                continue;
            }
            _ => {}
        }
        let raw = token.strip_prefix("--").context("unknown flag")?;
        let key = match raw {
            "dry-run" => "dryRun",
            "yes" => "confirm",
            "to" => "destination",
            k => k,
        };
        ensure!(args.get(key).is_none(), "duplicate {token}");
        args[key] = if matches!(key, "overwrite" | "dryRun" | "confirm") {
            Value::Bool(true)
        } else {
            let value = iter
                .next()
                .with_context(|| format!("expected a value after {token}"))?;
            match key {
                "size" => json!(bytes(value)?),
                "start" | "duration" => json!(value.parse::<f64>()?),
                "quality" if group == "image" => json!(value.parse::<u64>()?),
                "width" | "height" | "x" | "y" | "dpi" | "first" | "last" | "degrees"
                | "tolerance" | "length" | "offset" | "ms" => json!(value.parse::<u64>()?),
                _ => json!(value),
            }
        }
    }
    if id == "archive.extract" && args.get("entry").is_none() {
        id = "archive.extract-all".into()
    }
    if id == "fs.move" && inputs.len() > 1 && out.is_none() && args.get("destination").is_none() {
        args["destination"] = json!(inputs.pop().unwrap());
    }
    if id == "fs.rename"
        && inputs.len() == 2
        && args.get("prefix").is_none()
        && args.get("name").is_none()
    {
        args["name"] = json!(inputs.pop().unwrap());
    }
    if id == "pdf.extract"
        && let Some(range) = args
            .get_mut("pages")
            .and_then(|v| v.as_str().map(String::from))
    {
        let (first, last) = range.split_once('-').unwrap_or((&range, &range));
        args["first"] = json!(first.parse::<u32>()?);
        args["last"] = json!(last.parse::<u32>()?);
        args.as_object_mut().unwrap().remove("pages");
    }
    if matches!(
        id.as_str(),
        "image.resize" | "image.convert" | "image.compress"
    ) && inputs.len() > 1
    {
        if id == "image.compress" && args.get("quality").is_none() && args.get("size").is_none() {
            args["quality"] = json!(90)
        }
        id = "image.batch".into()
    }
    let tool = tools
        .iter()
        .find(|t| t["id"] == id)
        .with_context(|| format!("unknown operation {id}"))?;
    if help {
        return Ok(tool.clone());
    }
    let fields = &tool["inputSchema"]["properties"];
    let first = inputs.first().copied().unwrap_or_default();
    if fields.get("inputs").is_some() {
        ensure!(!inputs.is_empty(), "supply input files");
        args["inputs"] = json!(inputs);
    } else if fields.get("input").is_some() || fields.get("root").is_some() {
        ensure!(inputs.len() == 1, "expected one input");
        args[if fields.get("root").is_some() {
            "root"
        } else {
            "input"
        }] = json!(first);
    } else if !inputs.is_empty() {
        ensure!(
            fields.get("text").is_some() && inputs.len() == 1,
            "unexpected input"
        );
        args["text"] = json!(first);
    }
    let dest = if fields.get("directory").is_some() {
        "directory"
    } else if fields.get("destination").is_some() {
        "destination"
    } else {
        "output"
    };
    if let Some(output) = out {
        args[dest] = json!(output)
    } else if fields.get(dest).is_some() && args.get(dest).is_none() && dest != "destination" {
        let ext = match id.as_str() {
            "image.compress" => Some("jpg"),
            "image.remove-background" => Some("png"),
            "pdf.text-docx" => Some("docx"),
            "media.compress" => Some("mp4"),
            "media.frame" => Some("png"),
            "media.mp3" => Some("mp3"),
            "media.wav" => Some("wav"),
            "archive.create" => Some("zip"),
            "csv.json" => Some("json"),
            _ if dest == "directory" => None,
            _ if group == "pdf" => Some("pdf"),
            "image.convert" | "text.write" => bail!("supply -o OUTPUT"),
            _ => Path::new(first).extension().and_then(|e| e.to_str()),
        };
        args[dest] = json!(sibling(first, verb, ext)?)
    }
    if id == "fs.delete" && args.get("confirm").is_none() {
        args["confirm"] = json!(false)
    }
    rt.invoke(&id, args, limit)
}
