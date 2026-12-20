use crate::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use std::io::{Read, Seek, SeekFrom};
pub fn invoke(id: &str, a: &Value, limit: &Limit) -> Result<Value> {
    let text = || s(a, "text");
    let input = || s(a, "input").map(Path::new);
    let output = || s(a, "output");
    Ok(match id {
        "fs.find" | "fs.list" => {
            let mut dirs = vec![PathBuf::from(s(a, "root")?)];
            let mut files = vec![];
            let mut count = 0;
            while let Some(dir) = dirs.pop() {
                for entry in fs::read_dir(dir)? {
                    limit.check()?;
                    count += 1;
                    ensure!(count <= 10000, "inventory limit");
                    let e = entry?;
                    let p = e.path();
                    let kind = e.file_type()?;
                    if kind.is_symlink() {
                        continue;
                    }
                    if id == "fs.find" {
                        if kind.is_dir() {
                            dirs.push(p);
                            continue;
                        }
                        if !kind.is_file() {
                            continue;
                        }
                        if let Some(exts) = a["extensions"].as_array() {
                            let ext = p.extension().unwrap_or_default().to_string_lossy();
                            if !exts
                                .iter()
                                .any(|x| x.as_str().unwrap_or_default().eq_ignore_ascii_case(&ext))
                            {
                                continue;
                            }
                        }
                    }
                    files.push(json!({"path":p,"name":e.file_name().to_string_lossy(),"directory":kind.is_dir()}));
                }
            }
            files.sort_by(|x, y| x["path"].as_str().cmp(&y["path"].as_str()));
            json!({"files":files})
        }
        "fs.inspect" => {
            let m = input()?.metadata()?;
            json!({"bytes":m.len(),"directory":m.is_dir()})
        }
        "fs.sha256" => json!({"sha256":sha(input()?,limit)?}),
        "fs.copy" => {
            let mut src = fs::File::open(input()?)?;
            let mut dst = fs::File::create(output()?)?;
            let mut block = [0; 65536];
            loop {
                limit.check()?;
                let n = src.read(&mut block)?;
                if n == 0 {
                    break;
                }
                dst.write_all(&block[..n])?;
            }
            json!({})
        }
        "fs.range" => {
            let n = a["length"].as_u64().context("length")?;
            ensure!(n <= 1 << 20, "range too large");
            let mut f = fs::File::open(input()?)?;
            f.seek(SeekFrom::Start(a["offset"].as_u64().context("offset")?))?;
            let mut buf = Vec::new();
            f.take(n).read_to_end(&mut buf)?;
            json!({"hex":buf.iter().map(|b|format!("{b:02x}")).collect::<String>(),"base64":STANDARD.encode(buf)})
        }
        "text.read" => {
            ensure!(input()?.metadata()?.len() <= 8 << 20, "read limit");
            json!({"text":fs::read_to_string(input()?)?})
        }
        "text.write" => {
            fs::write(output()?, text()?)?;
            json!({})
        }
        "text.count" => {
            let t = text()?;
            json!({"lines":t.lines().count(),"words":t.split_whitespace().count(),"characters":t.chars().count()})
        }
        "text.sort" => {
            let mut lines = text()?.lines().collect::<Vec<_>>();
            lines.sort_unstable();
            if a["unique"] == true {
                lines.dedup()
            }
            json!({"text":lines.join("\n")})
        }
        "text.replace" => {
            let (t, p, r) = (text()?, s(a, "pattern")?, s(a, "replacement")?);
            ensure!(
                t.len() + t.matches(p).count().saturating_mul(r.len()) < 16 << 20,
                "replacement too large"
            );
            json!({"text":t.replace(p,r)})
        }
        "text.search" => {
            let re = regex::Regex::new(s(a, "pattern")?)?;
            let mut found = vec![];
            for m in re.find_iter(text()?) {
                limit.check()?;
                ensure!(found.len() < 10000, "match limit");
                found.push(m.as_str())
            }
            json!({"matches":found})
        }
        "text.base64" => {
            json!({"text":if a["decode"]==true{String::from_utf8(STANDARD.decode(text()?)?)?}else{STANDARD.encode(text()?)}})
        }
        "data.format" => {
            json!({"text":serde_json::to_string_pretty(&serde_json::from_str::<Value>(text()?)?)?})
        }
        "time.sleep" => {
            let ms = a["ms"].as_u64().context("ms")?;
            let start = Instant::now();
            while start.elapsed().as_millis() < ms as u128 {
                limit.check()?;
                std::thread::sleep(Duration::from_millis(ms.min(10)))
            }
            json!({"ms":ms})
        }
        "system.info" => {
            json!({"os":std::env::consts::OS,"arch":std::env::consts::ARCH,"threads":std::thread::available_parallelism()?.get()})
        }
        _ => return extra::invoke(id, a, limit),
    })
}
