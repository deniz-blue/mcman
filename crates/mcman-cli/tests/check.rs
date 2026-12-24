mod common;

use std::{
    fs::{self, File},
    io::Write,
    path::Path,
};

use common::mcman;
use tempfile::TempDir;
use zip::{write::FileOptions, ZipWriter};

fn jar(path: &Path, id: &str, depends: &str) {
    let mut archive = ZipWriter::new(File::create(path).expect("creates the jar"));
    archive
        .start_file("fabric.mod.json", FileOptions::default())
        .expect("starts a file");
    write!(
        archive,
        r#"{{"schemaVersion": 1, "id": "{id}", "version": "1", "depends": {{{depends}}}}}"#
    )
    .expect("writes the metadata");
    archive.finish().expect("finishes the jar");
}

fn project(jars: &[(&str, &str)]) -> TempDir {
    let directory = TempDir::new().expect("a temp dir");
    let platforms = "platform minecraft version=\"1.21.1\"\nplatform fabric loader=\"0.16.0\"\n";
    let entries: String = jars
        .iter()
        .map(|(id, depends)| {
            jar(&directory.path().join(format!("{id}.jar")), id, depends);
            format!("    use file \"{id}.jar\"\n")
        })
        .collect();
    let manifest = format!(
        "meta name=test version=\"1\"\n{platforms}dir mods {{\n{entries}}}\n\
         target server path=\"build/server\" type=server\n\
         target client path=\"build/client\" type=client\n"
    );
    let locked: String = ["server", "client"]
        .iter()
        .map(|name| format!("target {name} type={name} {{\n{platforms}}}\n"))
        .collect();

    fs::write(directory.path().join("mcman.kdl"), manifest).expect("writes the manifest");
    fs::write(
        directory.path().join("mcman.lock"),
        format!("lock version=1\n{locked}"),
    )
    .expect("writes the lockfile");

    directory
}

fn check(directory: &Path) -> (bool, String, String) {
    let output = mcman(directory, |command| {
        command.arg("check");
    });

    (
        output.status.success(),
        String::from_utf8(output.stdout).expect("utf-8"),
        String::from_utf8(output.stderr).expect("utf-8"),
    )
}

#[test]
fn errors_are_listed_once_per_set_of_targets_and_fail() {
    let project = project(&[("a", r#""gone": "*""#)]);
    let (succeeded, stdout, stderr) = check(project.path());

    assert!(!succeeded);
    assert_eq!(
        stdout,
        "server, client\n  error    a needs gone, which is missing\n\n"
    );
    assert!(stderr.contains("1 error"), "{stderr}");
}

#[test]
fn a_pack_with_nothing_wrong() {
    let project = project(&[("a", r#""b": "*""#), ("b", "")]);
    let (succeeded, stdout, stderr) = check(project.path());

    assert!(succeeded, "{stderr}");
    assert_eq!(stdout, "Nothing wrong found.\n");
}
