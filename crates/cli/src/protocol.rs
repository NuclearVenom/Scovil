use anyhow::{Context, Result, bail, ensure};
use scovil_core::{Limit, Runtime, error, s};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{self, BufRead, Read},
    sync::{Arc, Mutex},
    thread,
};

type Jobs = Arc<Mutex<BTreeMap<u64, (Limit, Value)>>>;
const MAX: u64 = 1024 * 1024;
fn send(value: Value) {
    if let Ok(text) = serde_json::to_string(&value) {
        println!("{text}")
    }
}
fn answer(rt: &Runtime, id: &Value, result: Result<Value>) -> Value {
    match result.and_then(|v| rt.bounded(v)) {
        Ok(v) => json!({"id":id,"result":v}),
        Err(e) => {
            let mut err = error(e);
            if err.to_string().len() > 65536 {
                err = json!({"code":"error_too_large"})
            }
            json!({"id":id,"error":err})
        }
    }
}
pub fn run(rt: Runtime) -> Result<()> {
    let mut reader = io::stdin().lock();
    let mut hello = false;
    let mut serial = 0u64;
    let jobs: Jobs = Arc::default();
    let mut workers = Vec::<thread::JoinHandle<()>>::new();
    loop {
        let mut buf = vec![];
        if reader.by_ref().take(MAX + 1).read_until(b'\n', &mut buf)? == 0 {
            break;
        }
        if buf.len() as u64 > MAX {
            if buf.last() != Some(&b'\n') {
                reader.skip_until(b'\n')?;
            }
            send(json!({"id":null,"error":{"code":"frame_too_large"}}));
            continue;
        }
        let request: Value = match serde_json::from_slice(&buf) {
            Ok(v) => v,
            Err(_) => {
                send(json!({"id":null,"error":{"code":"invalid_json"}}));
                continue;
            }
        };
        let id = request["id"].clone();
        if !(id.is_number() || id.is_string() && id.as_str().unwrap().len() <= 128) {
            send(json!({"id":null,"error":{"code":"invalid_id"}}));
            continue;
        }
        let params = request["params"].clone();
        let outcome = (|| -> Result<Option<Value>> {
            let method = s(&request, "method")?;
            if method == "hello" {
                ensure!(params["version"] == 1, "supported version: 1");
                hello = true;
                return Ok(Some(json!({"version":1,"maxFrame":MAX,"concurrency":4})));
            }
            ensure!(hello, "send hello first");
            Ok(Some(match method {
                "tools.list" => json!(rt.tools()?),
                "tools.describe" => rt
                    .tools()?
                    .into_iter()
                    .find(|t| t["id"] == params["operation"])
                    .context("unknown operation")?,
                "package.list" => {
                    let st = rt.state()?;
                    json!({"catalog":st.catalog,"installed":st.installed.keys().collect::<Vec<_>>()})
                }
                "job.status" | "job.cancel" => {
                    let job = params["job"].as_u64().context("job number")?;
                    let guard = jobs.lock().unwrap();
                    let (control, status) = guard.get(&job).context("unknown job")?;
                    if method == "job.cancel" {
                        control.cancel()
                    }
                    status.clone()
                }
                "invoke" | "job.submit" | "package.install" => {
                    let install = method == "package.install";
                    ensure!(
                        !install || rt.auto,
                        "start with --auto-install to authorize installs"
                    );
                    let op = s(&params, if install { "package" } else { "operation" })?.to_owned();
                    workers.retain(|w| !w.is_finished());
                    ensure!(workers.len() < 4, "server busy");
                    let limit = Limit::new(
                        params["timeoutMs"]
                            .as_u64()
                            .unwrap_or(rt.timeout)
                            .min(rt.timeout),
                    );
                    serial += 1;
                    let job = serial;
                    let mut map = jobs.lock().unwrap();
                    if map.len() >= 64
                        && let Some(done) = map
                            .iter()
                            .find(|(_, (_, v))| v["state"] != "running")
                            .map(|(k, _)| *k)
                    {
                        map.remove(&done);
                    }
                    map.insert(job, (limit.clone(), json!({"job":job,"state":"running"})));
                    drop(map);
                    let id = id.clone();
                    let runtime = rt.task();
                    let jobs = jobs.clone();
                    let detached = method == "job.submit";
                    let progress = params["progress"] == true;
                    if detached {
                        send(json!({"id":id,"result":{"job":job}}))
                    }
                    if progress {
                        send(json!({"id":id,"event":"progress","job":job,"state":"running"}))
                    }
                    workers.push(thread::spawn(move || {
                        let result = if install {
                            runtime.install(&[op], None, None, "install", &limit)
                        } else {
                            runtime.invoke(
                                &op,
                                params.get("input").cloned().unwrap_or(json!({})),
                                &limit,
                            )
                        };
                        let response = answer(&runtime, &id, result);
                        drop(runtime);
                        let state = if response["error"]["code"] == "cancelled" {
                            "cancelled"
                        } else if response.get("error").is_some() {
                            "failed"
                        } else {
                            "complete"
                        };
                        let status = json!({"job":job,"state":state,"response":response});
                        jobs.lock().unwrap().insert(job, (limit, status));
                        if progress {
                            send(json!({"id":id,"event":"progress","job":job,"state":state}))
                        }
                        if !detached {
                            send(response)
                        }
                    }));
                    return Ok(None);
                }
                _ => bail!("unknown method"),
            }))
        })();
        match outcome {
            Ok(None) => {}
            Ok(Some(v)) => send(answer(&rt, &id, Ok(v))),
            Err(e) => send(answer(&rt, &id, Err(e))),
        }
    }
    for worker in workers {
        let _ = worker.join();
    }
    Ok(())
}
