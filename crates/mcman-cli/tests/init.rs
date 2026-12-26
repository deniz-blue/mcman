mod common;

use common::mcman;
use tempfile::TempDir;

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
