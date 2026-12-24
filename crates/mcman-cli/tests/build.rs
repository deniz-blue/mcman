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
