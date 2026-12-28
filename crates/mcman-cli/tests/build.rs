mod common;

use common::{mcman, mcman_with_store};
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
    assert!(said.contains("an mrpack can't say"), "{said}");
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
    assert!(said.contains("version 2 was built before"), "{said}");

    clean();
    std::fs::remove_file(project.path().join(".mcman.state.json")).expect("removes the state");
    let said = build("four");
    assert!(!said.contains("was built before"), "{said}");
}

#[test]
fn a_second_build_counts_what_it_reused_on_one_line() {
    let project = TempDir::new().expect("a temp dir");
    let store = TempDir::new().expect("a temp dir");
    let write = |name: &str, contents: &str| {
        std::fs::write(project.path().join(name), contents).expect("writes the file");
    };
    write(
        "mcman.kdl",
        r#"
platform minecraft version="1.21.1"
use file "./options.txt"
target one path="./one"
target two path="./two"
"#,
    );
    write("options.txt", "fov:90");
    let build = || {
        let output = mcman_with_store(project.path(), store.path(), |command| {
            command.arg("build");
        });
        let said = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(output.status.success(), "{said}");
        said
    };

    build();
    let said = build();

    assert!(said.contains("Skipped 1 locked entry"), "{said}");
    assert_eq!(said.matches("Resolved options.txt").count(), 1, "{said}");
    assert!(!said.contains("(one"), "every target uses it:\n{said}");
}

#[test]
fn each_finished_target_gets_one_built_line_with_its_folder() {
    let project = TempDir::new().expect("a temp dir");
    let write = |name: &str, contents: &str| {
        std::fs::write(project.path().join(name), contents).expect("writes the file");
    };
    write(
        "mcman.kdl",
        r#"
use file "./options.txt"
target copied path="./out/copied"
target blocked path="./blocked"
target pack path="./pack" type=unsup
target bare
"#,
    );
    write("options.txt", "fov:90");
    write("blocked", "a file where the folder should go");
    let failing_build = || {
        let output = mcman(project.path(), |command| {
            command.arg("build");
        });
        let said = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(!output.status.success(), "{said}");
        said
    };

    for said in [failing_build(), failing_build()] {
        let built: Vec<&str> = said
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with("Built "))
            .collect();

        assert_eq!(built.len(), 3, "{said}");
        assert_eq!(built[0], "Built copied 6 B  ./out/copied", "{said}");
        assert!(built[1].starts_with("Built pack version 1 "), "{said}");
        assert!(built[1].ends_with("  ./pack"), "{said}");
        assert_eq!(built[2], "Built bare 6 B  ./", "{said}");
        for gone in ["Copied", "Exported", "Caching", "Skipped copied"] {
            assert!(!said.contains(gone), "{gone}: {said}");
        }
    }
}

#[test]
fn a_piped_line_is_written_whole() {
    let project = TempDir::new().expect("a temp dir");
    let folder =
        "./a-folder-with-a-name-long-enough/to-pass-seventy-two-columns/when-it-is-printed";
    std::fs::write(
        project.path().join("mcman.kdl"),
        format!("target out path=\"{folder}\"\n"),
    )
    .expect("writes the manifest");

    let output = mcman(project.path(), |command| {
        command.arg("build");
    });

    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}");
    assert!(
        said.lines()
            .any(|line| line.trim_start() == format!("Built out 0 B  {folder}")),
        "{said}"
    );
}

#[test]
fn what_only_some_targets_use_names_them_at_the_end() {
    let project = TempDir::new().expect("a temp dir");
    let store = TempDir::new().expect("a temp dir");
    let write = |name: &str, contents: &str| {
        std::fs::write(project.path().join(name), contents).expect("writes the file");
    };
    write(
        "mcman.kdl",
        r#"
use file "./options.txt"
group some {
    use file "./server.properties"
    target one path="./one"
}
target two path="./two"
"#,
    );
    write("options.txt", "fov:90");
    write("server.properties", "motd=hi");

    let output = mcman_with_store(project.path(), store.path(), |command| {
        command.arg("build");
    });
    let said = String::from_utf8_lossy(&output.stderr).into_owned();

    assert!(output.status.success(), "{said}");
    assert!(said.contains("Resolved server.properties (one)"), "{said}");
    assert_eq!(said.matches("Resolved options.txt").count(), 1, "{said}");
    assert!(!said.contains("options.txt ("), "{said}");
}
