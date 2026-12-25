mod common;

use std::{fs, process::Output};

use common::mcman;
use tempfile::TempDir;

const UNTIDY: &str = "dir mods{\n  use modrinth \"sodium\"   // keep me\n}\n";
const TIDY: &str = "dir mods {\n    use modrinth sodium // keep me\n}\n";

fn said(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn fmt_rewrites_the_nearest_manifest() {
    let project = TempDir::new().unwrap();
    let manifest = project.path().join("mcman.kdl");
    fs::write(&manifest, UNTIDY).unwrap();
    let inside = project.path().join("files");
    fs::create_dir(&inside).unwrap();

    let output = mcman(&inside, |command| {
        command.arg("fmt");
    });

    assert!(output.status.success(), "{}", said(&output));
    assert_eq!(fs::read_to_string(manifest).unwrap(), TIDY);
}

#[test]
fn check_names_what_is_not_formatted_and_changes_nothing() {
    let project = TempDir::new().unwrap();
    fs::write(project.path().join("untidy.kdl"), UNTIDY).unwrap();
    fs::write(project.path().join("tidy.kdl"), TIDY).unwrap();
    let run = |arguments: &[&str]| {
        mcman(project.path(), |command| {
            command.arg("fmt").args(arguments);
        })
    };

    let output = run(&["--check", "untidy.kdl", "tidy.kdl"]);

    let said_by_it = said(&output);
    assert!(!output.status.success(), "{said_by_it}");
    assert!(
        said_by_it.contains("untidy.kdl") && !said_by_it.contains(" tidy.kdl"),
        "{said_by_it}"
    );
    assert_eq!(
        fs::read_to_string(project.path().join("untidy.kdl")).unwrap(),
        UNTIDY
    );

    assert!(run(&["untidy.kdl", "tidy.kdl"]).status.success());
    assert!(run(&["--check", "untidy.kdl", "tidy.kdl"]).status.success());
}

#[test]
fn a_file_that_is_not_kdl_stops_the_rest_from_being_written() {
    let project = TempDir::new().unwrap();
    fs::write(project.path().join("untidy.kdl"), UNTIDY).unwrap();
    fs::write(project.path().join("broken.kdl"), "dir {\n").unwrap();

    let output = mcman(project.path(), |command| {
        command.args(["fmt", "untidy.kdl", "broken.kdl"]);
    });

    assert!(!output.status.success());
    assert!(said(&output).contains("broken.kdl"), "{}", said(&output));
    assert_eq!(
        fs::read_to_string(project.path().join("untidy.kdl")).unwrap(),
        UNTIDY
    );
}

#[test]
fn a_new_project_is_already_formatted() {
    let project = TempDir::new().unwrap();
    let run = |arguments: &[&str]| {
        mcman(project.path(), |command| {
            command.args(arguments);
        })
    };
    assert!(run(&["init", "project"]).status.success());

    let output = run(&["fmt", "--check"]);

    assert!(output.status.success(), "{}", said(&output));
}
