mod common;

use std::{fs, path::Path};

use common::mcman;
use tempfile::TempDir;

const PLATFORMS: &str =
    "platform minecraft version=\"1.21.1\"\nplatform fabric loader=\"0.16.0\"\n";

fn project() -> TempDir {
    let directory = TempDir::new().expect("a temp dir");
    let write = |path: &str, contents: &str| {
        let path = directory.path().join(path);
        fs::create_dir_all(path.parent().expect("a folder")).expect("creates it");
        fs::write(path, contents).expect("writes the file");
    };
    write(
        "mcman.kdl",
        &format!(
            "meta name=test version=\"1\"\n{PLATFORMS}dir mods {{\n    use file \"own.jar\"\n}}\n\
             dir \".\" {{\n    use folder \"files\"\n}}\n\
             target server path=\"build/server\" type=server\n\
             target client path=\"build/client\" type=client\n"
        ),
    );
    let locked: String = ["server", "client"]
        .iter()
        .map(|name| format!("target {name} type={name} {{\n{PLATFORMS}}}\n"))
        .collect();
    write("mcman.lock", &format!("lock version=1\n{locked}"));
    write("own.jar", "a mod");
    write("files/config/a.toml", "a=1\n");

    directory
}

fn run(directory: &Path, arguments: &[&str]) -> (bool, String, String) {
    let output = mcman(directory, |command| {
        command.args(arguments);
    });
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).expect("text");

    (
        output.status.success(),
        text(output.stdout),
        text(output.stderr),
    )
}

fn changed_project() -> TempDir {
    let directory = project();
    let (built, _, errors) = run(directory.path(), &["build", "client"]);
    assert!(built, "{errors}");

    let client = directory.path().join("build/client");
    fs::write(client.join("config/a.toml"), "a=2\n").expect("changes it");
    fs::write(client.join("options.txt"), "fov:90\n").expect("adds it");
    fs::remove_file(client.join("mods/own.jar")).expect("removes it");

    directory
}

fn read(directory: &TempDir, path: &str) -> String {
    fs::read_to_string(directory.path().join(path)).expect("reads")
}

#[test]
fn without_a_terminal_the_changes_are_only_listed() {
    let directory = changed_project();
    let manifest = read(&directory, "mcman.kdl");

    for arguments in [&["pull", "client"][..], &["pull", "client", "--dry-run"]] {
        let (succeeded, listed, errors) = run(directory.path(), arguments);

        assert!(succeeded, "{errors}");
        assert_eq!(
            listed,
            "Changes in build/client:\n\n\
             Picked:\n  changed      config/a.toml: copy to files/config/a.toml (also used by server)\n\n\
             Not picked unless you choose them:\n\
             \x20 new          options.txt: copy to files/options.txt (also goes to server)\n\
             \x20 removed      mods/own.jar: remove own.jar (also used by server)\n\n"
        );
    }

    assert_eq!(read(&directory, "mcman.kdl"), manifest);
    assert_eq!(read(&directory, "files/config/a.toml"), "a=1\n");
}

#[test]
fn named_files_and_then_all_are_taken() {
    let directory = changed_project();

    let (succeeded, said, errors) = run(directory.path(), &["pull", "client", "config/a.toml"]);
    assert!(succeeded, "{errors}");
    assert_eq!(
        said,
        "Taken into the project:\n  changed      config/a.toml: copy to files/config/a.toml (also used by server)\n\n"
    );
    assert_eq!(read(&directory, "files/config/a.toml"), "a=2\n");

    let (succeeded, said, errors) = run(directory.path(), &["pull", "client", "--all"]);
    assert!(succeeded, "{errors}");
    assert_eq!(
        said,
        "Taken into the project:\n  new          options.txt: copy to files/options.txt (also goes to server)\n\n\
         Left alone:\n  removed      mods/own.jar: remove own.jar (also used by server)\n\n"
    );
    assert_eq!(read(&directory, "files/options.txt"), "fov:90\n");
    assert!(read(&directory, "mcman.kdl").contains("own.jar"));

    let (succeeded, said, errors) = run(directory.path(), &["pull", "client", "mods/own.jar"]);
    assert!(succeeded, "{errors}");
    assert!(said.starts_with("Taken into the project:"), "{said}");
    assert!(!read(&directory, "mcman.kdl").contains("own.jar"));

    let (succeeded, said, errors) = run(directory.path(), &["pull", "client"]);
    assert!(succeeded, "{errors}");
    assert_eq!(said, "Nothing to pull from build/client.\n");
}

#[test]
fn a_name_that_is_not_listed_and_an_unbuilt_target_are_errors() {
    let directory = changed_project();

    let (succeeded, _, errors) = run(directory.path(), &["pull", "client", "mods/nope.jar"]);
    assert!(!succeeded);
    assert!(
        errors.contains("`mods/nope.jar` is not one of the changes"),
        "{errors}"
    );

    let (succeeded, _, errors) = run(directory.path(), &["pull", "server"]);
    assert!(!succeeded);
    assert!(errors.contains("mcman build server"), "{errors}");
}
