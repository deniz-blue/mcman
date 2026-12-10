use std::{path::Path, process::Command};

use tempfile::TempDir;

#[test]
fn a_relative_pack_path_is_read_from_the_working_directory() {
    let project = TempDir::new().expect("a temp dir");
    let store = TempDir::new().expect("a temp dir");

    let output = Command::new(env!("CARGO_BIN_EXE_mcman"))
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/init"))
        .arg("--store")
        .arg(store.path())
        .args(["init", "project"])
        .arg(project.path())
        .args(["--from", "pack/pack.toml"])
        .output()
        .expect("mcman runs");

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let manifest =
        std::fs::read_to_string(project.path().join("mcman.kdl")).expect("a manifest was written");
    assert!(manifest.contains("./files/config"), "{manifest}");
}
