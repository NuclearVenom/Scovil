use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::io;

pub fn field<'a>(args: &'a Value, key: &str) -> Result<&'a str> {
    args[key]
        .as_str()
        .with_context(|| format!("expected string {key}"))
}
pub fn number(args: &Value, key: &str) -> Result<u32> {
    Ok(args[key]
        .as_u64()
        .with_context(|| format!("expected unsigned {key}"))?
        .try_into()?)
}
pub fn serve(run: fn(&str, &Value) -> Result<Value>) {
    let result = (|| -> Result<Value> {
        let req: Value = serde_json::from_reader(io::stdin().lock())?;
        ensure!(req["protocol"] == 1, "worker protocol mismatch");
        let op = field(&req, "operation")?;
        if op == "health" {
            return Ok(json!({"healthy":true}));
        }
        run(op, &req["input"])
    })();
    println!(
        "{}",
        match result {
            Ok(v) => json!({"protocol":1,"result":v}),
            Err(e) => json!({"protocol":1,"error":format!("{e:#}")}),
        }
    );
}
