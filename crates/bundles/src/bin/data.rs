use anyhow::{Result, ensure};
use scovil_worker::*;
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs::File, io::Write};
fn main() {
    serve(run)
}
fn run(op: &str, a: &Value) -> Result<Value> {
    let mut csv = csv::Reader::from_path(field(a, "input")?)?;
    let headers = csv.headers()?.clone();
    if op == "csv.read" {
        let mut rows = vec![];
        for r in csv.records() {
            let r = r?;
            ensure!(rows.len() < 10000, "use csv.json for large tables");
            rows.push(r.iter().map(String::from).collect::<Vec<_>>());
        }
        return Ok(json!({"headers":headers.iter().collect::<Vec<_>>(),"rows":rows}));
    }
    ensure!(
        op == "csv.json" && headers.iter().collect::<BTreeSet<_>>().len() == headers.len(),
        "expected unique headers"
    );
    let mut out = std::io::BufWriter::new(File::create(field(a, "output")?)?);
    let mut count = 0;
    write!(out, "[")?;
    for row in csv.records() {
        if count > 0 {
            write!(out, ",")?
        }
        let r = row?;
        let record: serde_json::Map<_, _> = headers
            .iter()
            .zip(r.iter())
            .map(|(k, v)| (k.to_owned(), json!(v)))
            .collect();
        serde_json::to_writer(&mut out, &record)?;
        count += 1;
    }
    write!(out, "]")?;
    out.flush()?;
    Ok(json!({"records":count}))
}
