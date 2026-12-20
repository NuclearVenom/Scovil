#[path = "system/fixture.rs"]
mod fixture;
use scovil_core::{Limit, Runtime, known};
use serde_json::{Value, json};
use std::{fs, path::PathBuf, process::Command};

#[test]
fn every_basics_example_and_binary_comparison() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let rt = Runtime {
        home: root.join("state"),
        workspace: Some(root.clone()),
        offline: true,
        auto: false,
        manager: Default::default(),
        timeout: 5000,
        memory: 32 << 20,
    };
    for name in ["file.txt", "a.txt", "b.txt"] {
        fs::write(root.join(name), "hello world").unwrap()
    }
    rt.registry(Some(("dev".into(), fixture::basics_registry(&dir))), None)
        .unwrap();
    rt.install(
        &["basics".into()],
        None,
        None,
        "install",
        &Limit::new(30000),
    )
    .unwrap();
    for op in known().iter().find(|v| v["id"] == "basics").unwrap()["operations"]
        .as_array()
        .unwrap()
    {
        let id = op["id"].as_str().unwrap();
        if matches!(id, "fs.move" | "fs.rename" | "fs.organize" | "fs.delete") {
            fs::create_dir_all(root.join("folder")).unwrap();
            for name in ["a.txt", "b.txt", "b.jpg"] {
                fs::write(root.join(name), "test").unwrap();
            }
        }
        let v = rt
            .invoke(id, op["examples"][0].clone(), &Limit::new(5000))
            .unwrap_or_else(|e| panic!("{id} failed: {e}"));
        match id {
            "fs.compare" => assert_eq!(v["equal"], true),
            "fs.duplicates" => assert_eq!(v["groups"][0].as_array().unwrap().len(), 2),
            "fs.join" => assert_eq!(v["bytes"], 22),
            "text.urlencode" => assert_eq!(v["text"], "hello%20world"),
            "text.urldecode" => assert_eq!(v["text"], "hello world"),
            "data.pointer" => assert_eq!(v["text"], "42"),
            _ => {}
        }
    }
    let e = rt
        .invoke("image.info", json!({"input":"file.txt"}), &Limit::new(5000))
        .unwrap_err();
    assert_eq!(scovil_core::error(e)["installable"], false);
}
#[test]
fn sample_script_and_artifacts() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let exe = env!("CARGO_BIN_EXE_scovil");
    let mut c = Command::new(exe);
    let index = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../registry/index.json");
    let result = c
        .current_dir(root)
        .env("SCOVIL_HOME", root)
        .args(["--offline", "registry", "add", "sample"])
        .arg(index)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    fs::write(root.join("test.js"),"console.log('starting'); return await scovil.units.convert({value:Number(scovil.args[0]),from:'km',to:'m'});").unwrap();
    let out = Command::new(exe)
        .current_dir(root)
        .env("SCOVIL_HOME", root)
        .args(["--offline", "--auto-install", "run", "test.js", "3"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&out.stdout).unwrap()["value"],
        3000.0
    );
    assert!(String::from_utf8_lossy(&out.stderr).contains("starting"));
    let rt = Runtime {
        home: root.into(),
        workspace: None,
        offline: true,
        auto: false,
        manager: Default::default(),
        timeout: 5000,
        memory: 32 << 20,
    };
    let v = json!({"text":"x".repeat(550000)});
    let artifact = rt.bounded(v.clone()).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(artifact["artifact"].as_str().unwrap()).unwrap())
            .unwrap(),
        v
    );
}
#[test]
fn update_running_copy_only() {
    let temp = tempfile::tempdir().unwrap();
    let source = PathBuf::from(env!("CARGO_BIN_EXE_scovil"));
    let copy = temp.path().join(source.file_name().unwrap());
    fs::copy(&source, &copy).unwrap();
    let checksum = scovil_core::packages::sha(&source, &Limit::new(30000)).unwrap();
    let out = Command::new(&copy)
        .current_dir(temp.path())
        .args(["self", "update", "--from"])
        .arg(&source)
        .args(["--sha256", &checksum])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(temp.path().join("scovil.previous").is_file());
    assert!(
        Command::new(copy)
            .arg("--version")
            .output()
            .unwrap()
            .status
            .success()
    );
}
