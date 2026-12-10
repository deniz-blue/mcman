use std::{
    path::Path,
    process::{Command, Output},
};

use tempfile::TempDir;

fn init_from(pack: &str, project: &Path) -> Output {
    let store = TempDir::new().expect("a temp dir");

    Command::new(env!("CARGO_BIN_EXE_mcman"))
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/init"))
        .arg("--store")
        .arg(store.path())
        .args(["init", "project"])
        .arg(project)
        .args(["--from", pack])
        .output()
        .expect("mcman runs")
}

#[test]
fn a_relative_pack_path_is_read_from_the_working_directory() {
    let project = TempDir::new().expect("a temp dir");

    let output = init_from("pack/pack.toml", project.path());

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let manifest =
        std::fs::read_to_string(project.path().join("mcman.kdl")).expect("a manifest was written");
    assert!(manifest.contains("./files/config"), "{manifest}");
}

#[test]
fn a_curseforge_metafile_is_named_as_unsupported() {
    let project = TempDir::new().expect("a temp dir");

    let output = init_from("curseforge-pack/pack.toml", project.path());

    let error = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(error.contains("mcman::packwiz_download_mode"), "{error}");
    assert!(error.contains("Just Enough Items (JEI)"), "{error}");
    assert!(!project.path().join("mcman.kdl").exists());
}

#[test]
fn modrinth_files_for_another_loader_stay_modrinth_entries() {
    let project = TempDir::new().expect("a temp dir");

    let output = init_from("modrinth-pack/pack.toml", project.path());

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let manifest =
        std::fs::read_to_string(project.path().join("mcman.kdl")).expect("a manifest was written");
    for entry in [
        r#"use modrinth modmenu version="6lgOkclV" loader=fabric"#,
        "use modrinth better-leaves version=w4ReEpuG loader=minecraft",
        "use modrinth complementary-reimagined version=fokAwHpM loader=iris",
    ] {
        assert!(manifest.contains(entry), "{entry} is missing:\n{manifest}");
    }
}
