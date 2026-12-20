use std::{path::Path, process::Command};
pub fn basics_registry(d: &tempfile::TempDir) -> String {
    let index = d.path().join("basics-registry");
    let pack = Path::new(env!("CARGO_BIN_EXE_scovil"))
        .with_file_name(format!("scovil-pack{}", std::env::consts::EXE_SUFFIX));
    let result = Command::new(pack)
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .arg("--out")
        .arg(&index)
        .arg("basics")
        .status()
        .expect("build the workspace first with cargo build --workspace");
    assert!(result.success());
    index.join("index.json").to_string_lossy().into_owned()
}
