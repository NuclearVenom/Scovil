use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use tempfile::TempDir;
#[path = "system/everyday.rs"]
mod everyday;
#[path = "system/fixture.rs"]
mod fixture;
fn basics(d: &TempDir) {
    cli(d, &["registry", "add", "dev", &fixture::basics_registry(d)]);
    cli(d, &["package", "install", "basics"]);
}
fn cmd(d: &TempDir) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_scovil"));
    c.current_dir(d.path())
        .env("SCOVIL_HOME", d.path().join("state"))
        .args(["--json", "--offline"]);
    c
}
fn call(d: &TempDir, args: &[&str], ok: bool) -> Value {
    let res = cmd(d).args(args).output().unwrap();
    assert_eq!(
        res.status.success(),
        ok,
        "{args:?} {} {}",
        String::from_utf8_lossy(&res.stderr),
        String::from_utf8_lossy(&res.stdout)
    );
    serde_json::from_slice(if ok { &res.stdout } else { &res.stderr }).unwrap()
}
fn invoke(d: &TempDir, op: &str, args: Value) -> Value {
    call(d, &[op, &args.to_string()], true)
}
fn cli(d: &TempDir, args: &[&str]) -> Value {
    call(d, args, true)
}
fn fail(d: &TempDir, args: &[&str]) -> Value {
    call(d, args, false)["error"].clone()
}

#[test]
fn js_paths_and_deadlines() {
    let d = tempfile::tempdir().unwrap();
    basics(&d);
    let file = "space 🪨 café.txt";
    let arg = json!({"output":file,"text":"été 東京"});
    invoke(&d, "text.write", arg.clone());
    assert!(
        fail(&d, &["text.write", &arg.to_string()])["message"]
            .as_str()
            .unwrap()
            .contains("exists")
    );
    assert_eq!(
        invoke(&d, "text.read", json!({"input":file}))["text"],
        "été 東京"
    );
    assert_eq!(
        cli(
            &d,
            &[
                "eval",
                "const f = async () => await scovil.text.count({text:'one two'}); return (await f()).words;"
            ]
        ),
        2
    );
    assert_eq!(
        cli(
            &d,
            &[
                "eval",
                "try {await scovil.text.read({input:'missing'})}catch(e){return e.code}"
            ]
        ),
        "execution_error"
    );
    assert_eq!(
        fail(&d, &["--timeout-ms", "60", "eval", "while(true){}"])["code"],
        "timeout"
    );
    assert_eq!(
        fail(
            &d,
            &[
                "--timeout-ms",
                "60",
                "eval",
                "await scovil.time.sleep({ms:2000})"
            ]
        )["code"],
        "timeout"
    );
    assert!(
        fail(
            &d,
            &[
                "--workspace",
                ".",
                "text.write",
                r#"{"output":"../denied.txt","text":"x"}"#
            ]
        )["message"]
            .as_str()
            .unwrap()
            .contains("outside")
    );
}
fn session(d: &TempDir, argv: &[&str], messages: Vec<Value>) -> Vec<Value> {
    let mut child = cmd(d)
        .args(argv)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut tx = child.stdin.take().unwrap();
    let mut rx = BufReader::new(child.stdout.take().unwrap());
    let mut replies = vec![];
    for msg in messages {
        writeln!(tx, "{msg}").unwrap();
        if msg.get("id").is_none() {
            continue;
        }
        loop {
            let mut line = String::new();
            assert!(rx.read_line(&mut line).unwrap() > 0);
            let value: Value = serde_json::from_str(&line).unwrap();
            let done = value["id"] == msg["id"] && value.get("event").is_none();
            replies.push(value);
            if done {
                break;
            }
        }
    }
    drop(tx);
    assert!(child.wait().unwrap().success());
    replies
}
#[test]
fn same_schemas_and_cancellation() {
    let d = tempfile::tempdir().unwrap();
    basics(&d);
    let schema = cli(&d, &["tools", "describe", "text.count"]);
    assert_eq!(cli(&d, &["eval", "scovil.describe('text.count')"]), schema);
    let r = session(
        &d,
        &["serve", "--stdio"],
        vec![
            json!({"id":1,"method":"hello","params":{"version":1}}),
            json!({"id":2,"method":"tools.describe","params":{"operation":"text.count"}}),
            json!({"id":3,"method":"job.submit","params":{"operation":"time.sleep","input":{"ms":3000},"progress":true}}),
            json!({"id":4,"method":"job.cancel","params":{"job":1}}),
            json!({"id":5,"method":"invoke","params":{"operation":"time.sleep","input":{"ms":100}}}),
            json!({"id":6,"method":"job.status","params":{"job":1}}),
        ],
    );
    assert_eq!(r[1]["result"], schema);
    assert!(r.iter().any(|v| v["event"] == "progress"));
    assert_eq!(r.last().unwrap()["result"]["state"], "cancelled");
    let m = session(
        &d,
        &["mcp", "serve"],
        vec![
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"scovil-test","version":"1"}}}),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}),
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"text.count","arguments":{"text":"a b"}}}),
        ],
    );
    let t = m[1]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "text.count")
        .unwrap();
    for k in ["inputSchema", "outputSchema"] {
        assert_eq!(t[k], schema[k])
    }
    assert_eq!(m[2]["result"]["structuredContent"]["words"], 2, "{m:?}");
}
fn registry(d: &TempDir, version: &str) {
    use scovil_core::{
        Limit,
        packages::{platform, sha},
    };
    use zip::{ZipWriter, write::SimpleFileOptions};
    let mut entries = vec![];
    for id in ["units", "first", "second"] {
        let mut m: Value =
            serde_json::from_str(include_str!("../../../packages/utilities/manifest.json"))
                .unwrap();
        m["id"] = json!(id);
        m["version"] = json!(version);
        m["operations"][0]["id"] = json!(format!("{id}.convert"));
        if id != "units" {
            m["dependencies"] = json!(["units"])
        }
        let file = format!("{id}-{version}.zip");
        let p = d.path().join(&file);
        let mut zip = ZipWriter::new(fs::File::create(&p).unwrap());
        for (name, body) in [
            ("manifest.json", m.to_string()),
            (
                "worker.js",
                include_str!("../../../packages/utilities/worker.js").to_owned(),
            ),
        ] {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        m["sha256"] = json!(sha(&p, &Limit::new(2000)).unwrap());
        m["target"] = json!(platform());
        m["url"] = json!(file);
        m["downloadBytes"] = json!(p.metadata().unwrap().len());
        entries.push(m);
    }
    fs::write(
        d.path().join("index.json"),
        json!({"schema":1,"packages":entries}).to_string(),
    )
    .unwrap()
}
#[test]
fn transactional_packages() {
    let d = tempfile::tempdir().unwrap();
    registry(&d, "1.0.0");
    cli(&d, &["registry", "add", "dev", "index.json"]);
    let input = r#"{"value":1,"from":"km","to":"m"}"#;
    assert_eq!(cli(&d, &["first.convert", input])["value"], 1000.0);
    assert_eq!(fs::read_dir(d.path().join("state/air")).unwrap().count(), 0);
    assert_eq!(cli(&d, &["package", "list"]), json!([]));
    let msgs = session(
        &d,
        &["--auto-install", "serve", "--stdio"],
        vec![
            json!({"id":1,"method":"hello","params":{"version":1}}),
            json!({"id":2,"method":"invoke","params":{"operation":"first.convert","input":{"value":1,"from":"km","to":"m"}}}),
            json!({"id":3,"method":"package.install","params":{"package":"second"}}),
        ],
    );
    assert_eq!(msgs[1]["result"]["value"], 1000.0);
    assert_eq!(msgs[2]["result"]["changed"], 1);
    let lock = cli(&d, &["package", "export-lock"]);
    assert_eq!(lock["requested"], json!(["first", "second"]));
    fs::write(d.path().join("lock.json"), lock.to_string()).unwrap();
    fail(&d, &["package", "remove", "units"]);
    cli(&d, &["package", "remove", "first", "second", "units"]);
    cli(&d, &["package", "install", "--lock", "lock.json"]);
    registry(&d, "1.1.0");
    fs::write(d.path().join("first-1.1.0.zip"), "corrupt").unwrap();
    fail(&d, &["package", "update", "--all"]);
    assert_eq!(cli(&d, &["package", "export-lock"]), lock);
    registry(&d, "1.1.0");
    cli(&d, &["package", "update", "--all"]);
    assert_eq!(cli(&d, &["package", "list"])[0]["version"], "1.1.0");
    cli(&d, &["package", "rollback"]);
    assert_eq!(cli(&d, &["package", "export-lock"]), lock);
    cli(&d, &["package", "repair", "units"]);
    cli(&d, &["package", "remove", "first", "second", "units"]);
    cli(&d, &["package", "install", "--from", "units-1.0.0.zip"]);
    let mut zip = zip::ZipWriter::new(fs::File::create(d.path().join("unsafe.zip")).unwrap());
    zip.start_file("../escape", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.finish().unwrap();
    fail(&d, &["package", "install", "--from", "unsafe.zip"]);
    assert!(!d.path().join("state/escape").exists());
}

fn fixture_pdf(path: &Path) {
    use lopdf::{Document, Object, dictionary};
    let mut doc = Document::with_version("1.5");
    let pages = doc.new_object_id();
    let mut kids = vec![];
    for _ in 0..2 {
        kids.push(Object::Reference(doc.add_object(dictionary!{"Type"=>"Page","Parent"=>pages,"MediaBox"=>vec![0.into(),0.into(),100.into(),100.into()]})));
    }
    doc.objects.insert(
        pages,
        dictionary! {"Type"=>"Pages","Kids"=>kids,"Count"=>2}.into(),
    );
    let root = doc.add_object(dictionary! {"Type"=>"Catalog","Pages"=>pages});
    doc.trailer.set("Root", root);
    doc.save(path).unwrap();
}
fn real_registry(d: &TempDir) {
    let p = PathBuf::from(
        std::env::var_os("SCOVIL_TEST_REGISTRY")
            .expect("set SCOVIL_TEST_REGISTRY to a packed index.json"),
    )
    .canonicalize()
    .unwrap();
    cli(d, &["registry", "add", "local", p.to_str().unwrap()]);
}
#[test]
#[ignore = "requires packed platform workers"]
fn conversions() {
    let d = tempfile::tempdir().unwrap();
    real_registry(&d);
    cli(
        &d,
        &["package", "install", "images", "pdf", "archives", "data"],
    );
    let root = d.path();
    image::RgbImage::from_pixel(80, 40, image::Rgb([20, 40, 60]))
        .save(root.join("café 1.png"))
        .unwrap();
    invoke(
        &d,
        "image.resize",
        json!({"input":"café 1.png","output":"small.png","width":12}),
    );
    let img = image::open(root.join("small.png")).unwrap().into_rgb8();
    assert_eq!(img.dimensions(), (12, 6));
    assert_eq!(img.get_pixel(1, 1).0, [20, 40, 60]);
    fixture_pdf(&root.join("two.pdf"));
    assert_eq!(
        invoke(&d, "pdf.info", json!({"input":"two.pdf"}))["pages"],
        2
    );
    invoke(
        &d,
        "pdf.extract",
        json!({"input":"two.pdf","first":2,"last":2,"output":"page.pdf"}),
    );
    assert_eq!(
        lopdf::Document::load(root.join("page.pdf"))
            .unwrap()
            .get_pages()
            .len(),
        1
    );
    fs::write(root.join("data.csv"), "id,city\n1,東京\n").unwrap();
    invoke(
        &d,
        "csv.json",
        json!({"input":"data.csv","output":"data.json"}),
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(root.join("data.json")).unwrap()).unwrap()[0]["city"],
        "東京"
    );
    invoke(
        &d,
        "archive.create",
        json!({"inputs":["data.json"],"output":"file.zip"}),
    );
    invoke(
        &d,
        "archive.extract",
        json!({"input":"file.zip","entry":"data.json","output":"back.json"}),
    );
    assert_eq!(
        fs::read(root.join("data.json")).unwrap(),
        fs::read(root.join("back.json")).unwrap()
    );
    fail(
        &d,
        &[
            "image.resize",
            r#"{"input":"two.pdf","output":"bad.png","width":10}"#,
        ],
    );
    assert!(!root.join("bad.png").exists());
}
#[test]
#[ignore = "requires packed media and ffmpeg + ffprobe"]
fn real_ffmpeg() {
    let d = tempfile::tempdir().unwrap();
    real_registry(&d);
    cli(&d, &["package", "install", "media"]);
    assert!(
        Command::new("ffmpeg")
            .current_dir(d.path())
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=0.25",
                "test.flac"
            ])
            .status()
            .unwrap()
            .success()
    );
    invoke(
        &d,
        "media.wav",
        json!({"input":"test.flac","output":"audio.wav"}),
    );
    let wav = fs::read(d.path().join("audio.wav")).unwrap();
    assert_eq!(&wav[..4], b"RIFF");
    assert!(wav.len() > 21000);
    assert_eq!(
        invoke(&d, "media.probe", json!({"input":"audio.wav"}))["streams"][0]["codec_name"],
        "pcm_s16le"
    );
    fs::write(d.path().join("bad.mp4"), "invalid").unwrap();
    fail(
        &d,
        &["media.wav", r#"{"input":"bad.mp4","output":"bad.wav"}"#],
    );
    assert!(!d.path().join("bad.wav").exists());
}

#[test]
fn fresh_air_and_primary() {
    let d = tempfile::tempdir().unwrap();
    let status = cli(&d, &["status"]);
    assert_eq!(status["mode"], "air");
    assert_eq!(status["installed"], json!([]));
    assert_eq!(cli(&d, &["primary", "list"]), json!([]));
    assert_eq!(cli(&d, &["primary", "install"])["changed"], 0);
    assert!(!d.path().join("state").exists());
    registry(&d, "1.0.0");
    cli(&d, &["registry", "add", "dev", "index.json"]);
    fail(&d, &["init", "--mode", "core"]);
    assert_eq!(cli(&d, &["status"]), status);
    let args = r#"{"value":2,"from":"km","to":"m"}"#;
    let dir = d.path().join("state/air");
    fs::create_dir_all(dir.join("run-old")).unwrap();
    fs::write(dir.join("run-old/lease"), "").unwrap();
    assert_eq!(cli(&d, &["first.convert", args])["value"], 2000.0);
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    fs::write(d.path().join("units-1.0.0.zip"), "damaged dependency").unwrap();
    assert!(
        fail(&d, &["first.convert", args])["message"]
            .as_str()
            .unwrap()
            .contains("checksum")
    );
    assert_eq!(fs::read_dir(dir).unwrap().count(), 0);
    assert_eq!(cli(&d, &["package", "list"]), json!([]));
}

#[test]
fn air_temporary_agent_jobs_and_failure_cleanup() {
    let d = tempfile::tempdir().unwrap();
    registry(&d, "1.0.0");
    cli(&d, &["registry", "add", "dev", "index.json"]);
    let replies = session(
        &d,
        &["serve", "--stdio"],
        vec![
            json!({"id":1,"method":"hello","params":{"version":1}}),
            json!({"id":2,"method":"invoke","params":{"operation":"first.convert","input":{"value":1,"from":"km","to":"m"}}}),
            json!({"id":3,"method":"package.list"}),
        ],
    );
    assert_eq!(replies[1]["result"]["value"], 1000.0);
    assert_eq!(replies[2]["result"]["installed"], json!([]));
    let m = session(
        &d,
        &["mcp", "serve"],
        vec![
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"scovil-test","version":"1"}}}),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"second.convert","arguments":{"value":2,"from":"km","to":"m"}}}),
        ],
    );
    assert_eq!(m[1]["result"]["structuredContent"]["value"], 2000.0);
    fail(
        &d,
        &[
            "eval",
            r#"const f=scovil.import("first"); await f["first.convert"]({from:"km",to:"m",value:1}); throw Error("stop")"#,
        ],
    );
    assert_eq!(fs::read_dir(d.path().join("state/air")).unwrap().count(), 0);
    assert_eq!(cli(&d, &["package", "list"]), json!([]));
}

#[test]
#[ignore = "requires packed platform workers"]
fn air_parallel_fetch_and_reuse() {
    let d = tempfile::tempdir().unwrap();
    real_registry(&d);
    cli(&d, &["package", "install", "basics"]);
    // Local steps wait for the test harness. If the later literal call
    // isn't fetched concurrently, the harness never sees the worker.
    let script = r#"
        await scovil.text.write({output:"local.txt",text:"ready"});
        for(let i=0;i<200;i++){
            try { await scovil.text.read({input:"resume"}); break; }
            catch(e){await scovil.time.sleep({ms:50})}
        }
        const args={from:"km",to:"m",value:3};
        await scovil.invoke("units.convert",args);
        return await scovil["units"]["convert"](args);
    "#;
    let child = cmd(&d)
        .args(["eval", script])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let air = d.path().join("state/air");
    let mut fetched = false;
    for _ in 0..200 {
        if d.path().join("local.txt").is_file()
            && fs::read_dir(&air)
                .into_iter()
                .flatten()
                .flatten()
                .any(|run| {
                    fs::read_dir(run.path())
                        .into_iter()
                        .flatten()
                        .flatten()
                        .any(|p| p.path().join("worker.js").is_file())
                })
        {
            fetched = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    fs::write(d.path().join("resume"), "go").unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(fetched && out.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&out.stdout).unwrap()["value"],
        3000.0
    );
    assert_eq!(fs::read_dir(air).unwrap().count(), 0);
    assert_eq!(cli(&d, &["status"])["installed"], json!(["basics"]));
}

#[test]
#[ignore = "requires packed platform workers"]
fn core_direct_dispatch_and_air_recovery() {
    let d = tempfile::tempdir().unwrap();
    real_registry(&d);
    let result = cli(&d, &["init", "--mode", "core"]);
    assert_eq!(result["installed"].as_array().unwrap().len(), 7);
    assert_eq!(result["mode"], "core");
    assert_eq!(cli(&d, &["text", "count", "one two"])["words"], 2);
    fail(&d, &["package", "remove", "basics"]);
    let state: Value =
        serde_json::from_slice(&fs::read(d.path().join("state/state.json")).unwrap()).unwrap();
    let dir = d
        .path()
        .join("state")
        .join(state["installed"]["basics"]["dir"].as_str().unwrap());
    let worker = dir.join(format!("worker{}", std::env::consts::EXE_SUFFIX));
    fs::rename(&worker, dir.join("saved")).unwrap();
    fail(&d, &["text", "count", "hello"]);
    assert!(!d.path().join("state/air").exists());
    assert_eq!(cli(&d, &["init", "--mode", "air"])["mode"], "air");
    assert_eq!(cli(&d, &["text", "count", "hello"])["words"], 1);
    assert!(!worker.exists());
    cli(&d, &["package", "remove", "basics"]);
    assert!(!dir.exists());
    assert_eq!(cli(&d, &["text", "count", "hello world"])["words"], 2);
    assert_eq!(fs::read_dir(d.path().join("state/air")).unwrap().count(), 0);
    assert_eq!(cli(&d, &["package", "list"]).as_array().unwrap().len(), 6);
}
