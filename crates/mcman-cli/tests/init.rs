mod common;

use std::{path::Path, process::Output};

use common::mcman;
use tempfile::TempDir;

fn init_from(pack: &str, project: &Path) -> Output {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/init");

    mcman(&fixtures, |command| {
        command
            .args(["init", "project"])
            .arg(project)
            .args(["--from", pack]);
    })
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
fn a_packs_author_and_description_are_imported() {
    let project = TempDir::new().expect("a temp dir");

    let output = init_from("pack/pack.toml", project.path());

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let manifest =
        std::fs::read_to_string(project.path().join("mcman.kdl")).expect("a manifest was written");
    assert!(
        manifest.starts_with(r#"meta name=Src author=Someone version="1" description="Two words""#),
        "{manifest}"
    );
}

#[test]
fn a_curseforge_pack_without_an_api_key_says_what_to_set() {
    let project = TempDir::new().expect("a temp dir");

    let output = init_from("curseforge-pack/pack.toml", project.path());

    let error = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(error.contains("mcman::no_curseforge_key"), "{error}");
    assert!(error.contains("Just Enough Items (JEI)"), "{error}");
    assert!(error.contains("CURSEFORGE_API_KEY"), "{error}");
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

#[test]
fn configs_for_one_side_are_imported_for_that_side() {
    let source = TempDir::new().expect("a temp dir");
    let write = |path: &str, contents: &str| {
        let path = source.path().join(path);
        std::fs::create_dir_all(path.parent().expect("inside the project")).expect("a directory");
        std::fs::write(path, contents).expect("writes the file");
    };
    write(
        "mcman.kdl",
        r#"
meta version="1"
platform minecraft version="1.21.1"
dir config meta:side=client { use file "./client.toml" path="same.toml"; }
dir config meta:side=server { use file "./server.toml" path="same.toml"; }
target "pack" path="./out" type="mrpack"
"#,
    );
    write("client.toml", "for = \"client\"");
    write("server.toml", "for = \"server\"");
    let built = mcman(source.path(), |command| {
        command.arg("build");
    });
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );

    let project = TempDir::new().expect("a temp dir");
    let pack = source.path().join("out/pack.mrpack");
    let output = init_from(pack.to_str().expect("a utf-8 path"), project.path());

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let read = |path: &str| std::fs::read_to_string(project.path().join(path)).expect(path);
    assert_eq!(read("client-files/config/same.toml"), "for = \"client\"");
    assert_eq!(read("server-files/config/same.toml"), "for = \"server\"");
    let manifest = read("mcman.kdl");
    assert!(manifest.contains("dir . meta:side=client"), "{manifest}");
    assert!(manifest.contains("dir . meta:side=server"), "{manifest}");
}

#[test]
fn a_folder_that_does_not_exist_yet_gets_the_manifest_inside_it() {
    let parent = TempDir::new().expect("a temp dir");

    let output = mcman(parent.path(), |command| {
        command.args(["init", "project", "newdir"]);
    });

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(parent.path().join("newdir/mcman.kdl").is_file());
}

#[test]
fn a_path_ending_in_kdl_is_the_manifest_file() {
    let parent = TempDir::new().expect("a temp dir");

    let output = mcman(parent.path(), |command| {
        command.args(["init", "project", "servers/smp.kdl"]);
    });

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(parent.path().join("servers/smp.kdl").is_file());
}
