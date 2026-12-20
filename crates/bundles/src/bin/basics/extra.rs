use crate::*;
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read},
};
fn equal(a: &Path, b: &Path, limit: &Limit) -> Result<bool> {
    if a.metadata()?.len() != b.metadata()?.len() {
        return Ok(false);
    }
    let mut a = BufReader::new(fs::File::open(a)?);
    let mut b = BufReader::new(fs::File::open(b)?);
    loop {
        limit.check()?;
        let (x, y) = (a.fill_buf()?, b.fill_buf()?);
        let n = x.len().min(y.len());
        if n == 0 {
            return Ok(x.len() == y.len());
        }
        if x[..n] != y[..n] {
            return Ok(false);
        }
        a.consume(n);
        b.consume(n);
    }
}
pub fn invoke(id: &str, a: &Value, limit: &Limit) -> Result<Value> {
    let files = || -> Result<Vec<&Path>> {
        let list = a["inputs"].as_array().context("inputs")?;
        ensure!(
            !list.is_empty() && list.len() <= 10000,
            "expected 1 to 10000 files"
        );
        list.iter()
            .map(|v| Ok(Path::new(v.as_str().context("filename")?)))
            .collect()
    };
    let text = || s(a, "text");
    Ok(match id {
        "fs.verify" => {
            let expected = s(a, "sha256")?;
            ensure!(
                expected.len() == 64 && expected.bytes().all(|b| b.is_ascii_hexdigit()),
                "expected SHA-256 hex"
            );
            let actual = sha(Path::new(s(a, "input")?), limit)?;
            json!({"matches":actual.eq_ignore_ascii_case(expected),"actual":actual})
        }
        "fs.compare" => {
            let f = files()?;
            ensure!(f.len() == 2, "specify two files");
            json!({"equal":equal(f[0],f[1],limit)?})
        }
        "fs.join" => {
            let mut dest = fs::File::create(s(a, "output")?)?;
            let mut buf = [0; 65536];
            for p in files()? {
                let mut f = fs::File::open(p)?;
                loop {
                    limit.check()?;
                    let n = f.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }
                    dest.write_all(&buf[..n])?
                }
            }
            json!({})
        }
        "fs.duplicates" => {
            let mut groups: BTreeMap<String, Vec<Vec<&Path>>> = BTreeMap::new();
            for p in files()?
                .into_iter()
                .collect::<std::collections::BTreeSet<_>>()
            {
                let same = groups.entry(sha(p, limit)?).or_default();
                let mut found = false;
                for group in same.iter_mut() {
                    if equal(group[0], p, limit)? {
                        group.push(p);
                        found = true;
                        break;
                    }
                }
                if !found {
                    same.push(vec![p])
                }
            }
            json!({"groups":groups.into_values().flatten().filter(|g|g.len()>1).collect::<Vec<_>>()})
        }
        "text.clean" => {
            json!({"text":text()?.lines().map(str::trim_end).collect::<Vec<_>>().join("\n")})
        }
        "text.eol" => {
            let t = text()?.replace("\r\n", "\n").replace('\r', "\n");
            json!({"text":match s(a,"style")?{"lf"=>t,"crlf"=>t.replace('\n',"\r\n"),_=>bail!("use lf or crlf")}})
        }
        "text.urlencode" => {
            json!({"text":text()?.bytes().map(|b|if b.is_ascii_alphanumeric()||b"-_.~".contains(&b){char::from(b).to_string()}else{format!("%{b:02X}")}).collect::<String>()})
        }
        "text.urldecode" => {
            let mut bytes = text()?.bytes();
            let mut result = vec![];
            while let Some(b) = bytes.next() {
                if b == b'%' {
                    let mut next = || {
                        bytes
                            .next()
                            .and_then(|n| char::from(n).to_digit(16))
                            .context("bad percent escape")
                    };
                    result.push((next()? * 16 + next()?) as u8)
                } else {
                    result.push(b)
                }
            }
            json!({"text":String::from_utf8(result)?})
        }
        "data.pointer" => {
            json!({"text":serde_json::from_str::<Value>(text()?)?.pointer(s(a,"pointer")?).context("pointer not found")?.to_string()})
        }
        "data.validate" => match serde_json::from_str::<Value>(text()?) {
            Ok(_) => json!({"valid":true}),
            Err(e) => json!({"valid":false,"diagnostic":e.to_string()}),
        },
        "time.now" => {
            json!({"milliseconds":std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_millis()})
        }
        _ => bail!("unknown native operation"),
    })
}
