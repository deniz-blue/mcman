mod common;

use common::mcman;
use tempfile::TempDir;

#[test]
fn an_mrpack_says_it_cannot_keep_a_players_file() {
    let project = TempDir::new().expect("a temp dir");
    let write = |name: &str, contents: &str| {
        std::fs::write(project.path().join(name), contents).expect("writes the file");
    };
    write(
        "mcman.kdl",
        r#"
platform minecraft version="1.21.1"
meta version="1.0.0"
use file "./options.txt" meta:overwrite=#false
target out path="./out" type=mrpack
target pack path="./pack" type=packwiz
"#,
    );
    write("options.txt", "fov:90");

    let output = mcman(project.path(), |command| {
        command.arg("build");
    });

    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}");
    assert!(said.contains("out: an mrpack can't say"), "{said}");
    assert!(said.contains("options.txt"), "{said}");
    assert!(!said.contains("warning: pack"), "{said}");
}

#[test]
fn an_unsup_target_says_when_the_versions_built_before_are_gone() {
    let project = TempDir::new().expect("a temp dir");
    let write = |name: &str, contents: &str| {
        std::fs::write(project.path().join(name), contents).expect("writes the file");
    };
    write(
        "mcman.kdl",
        r#"
use file "./options.txt"
target pack path="./pack" type=unsup
"#,
    );
    let build = |options: &str| {
        write("options.txt", options);
        let output = mcman(project.path(), |command| {
            command.arg("build");
        });
        let said = String::from_utf8_lossy(&output.stderr).replace('\n', " ");
        assert!(output.status.success(), "{said}");
        said
    };
    let clean = || std::fs::remove_dir_all(project.path().join("pack")).expect("removes the pack");

    build("one");
    assert!(!build("two").contains("was built before"));

    clean();
    let said = build("three");
    assert!(said.contains("pack: version 2 was built before"), "{said}");

    clean();
    std::fs::remove_file(project.path().join(".mcman.state.json")).expect("removes the state");
    let said = build("four");
    assert!(!said.contains("was built before"), "{said}");
}
