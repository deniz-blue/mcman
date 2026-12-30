mod common;

use common::building::build_all;
use std::{
    fs::File,
    path::PathBuf,
    time::{Duration, SystemTime},
};

use mcman_resolve::reuse::LockfileReuse;
use mcman_store::Store;
use mcman_test_support::scratch_project::ScratchProject;

const MANIFEST: &str = r#"
use file "./options.txt"
target out path="./out"
"#;

async fn built_twice() -> ScratchProject {
    let project = ScratchProject::new(MANIFEST);
    project.write("options.txt", "fov:90");
    build(&project).await;
    build(&project).await;

    project
}

async fn build(project: &ScratchProject) {
    build_all(project, LockfileReuse::Prefer)
        .await
        .expect("builds");
}

fn modified(project: &ScratchProject, relative: &str) -> SystemTime {
    project
        .path(relative)
        .metadata()
        .and_then(|found| found.modified())
        .expect("the time of the file")
}

fn set_modified(project: &ScratchProject, relative: &str, time: SystemTime) {
    File::options()
        .write(true)
        .open(project.path(relative))
        .and_then(|file| file.set_modified(time))
        .expect("sets the time");
}

fn long_ago() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1)
}

fn record_of_seen_files(project: &ScratchProject) -> PathBuf {
    std::fs::read_dir(project.path("store/seen"))
        .expect("the folder of records")
        .next()
        .expect("a record")
        .expect("readable")
        .path()
}

fn claim_another_content(project: &ScratchProject, relative: &str, version: u32) {
    let record = record_of_seen_files(project);
    let text = std::fs::read_to_string(&record).expect("reads the record");
    let mut held: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    let file = project.path(relative).display().to_string();
    held["files"][&file]["key"] = "0".repeat(64).into();
    held["version"] = version.into();
    std::fs::write(record, held.to_string()).expect("writes the record");
}

async fn assert_edits_are_kept_and_deletions_undone(project: &ScratchProject) {
    project.write("out/options.txt", "fov:70");
    project.write("options.txt", "fov:80");
    build(project).await;
    assert_eq!(project.read("out/options.txt"), "fov:70");

    std::fs::remove_file(project.path("out/options.txt")).expect("removes the file");
    build(project).await;
    assert_eq!(project.read("out/options.txt"), "fov:80");
}

#[tokio::test]
async fn an_edit_that_keeps_the_size_and_the_time_is_not_overwritten() {
    let project = built_twice().await;
    let time = modified(&project, "out/options.txt");
    project.write("out/options.txt", "fov:70");
    set_modified(&project, "out/options.txt", time);
    project.write("options.txt", "fov:80");

    build(&project).await;

    assert_eq!(project.read("out/options.txt"), "fov:70");
}

#[tokio::test]
async fn an_edit_with_a_time_in_the_past_is_not_overwritten() {
    let project = built_twice().await;
    project.write("out/options.txt", "fov:70");
    set_modified(&project, "out/options.txt", long_ago());
    project.write("options.txt", "fov:80");

    build(&project).await;

    assert_eq!(project.read("out/options.txt"), "fov:70");
}

#[tokio::test]
async fn a_file_deleted_by_hand_is_written_again() {
    let project = built_twice().await;
    std::fs::remove_file(project.path("out/options.txt")).expect("removes the file");

    build(&project).await;

    assert_eq!(project.read("out/options.txt"), "fov:90");
}

#[tokio::test]
async fn a_new_version_of_an_unchanged_file_replaces_it() {
    let project = built_twice().await;
    project.write("options.txt", "fov:80");

    build(&project).await;

    assert_eq!(project.read("out/options.txt"), "fov:80");
}

#[tokio::test]
async fn a_second_build_leaves_the_state_file_alone() {
    let project = built_twice().await;
    let state = project.read(".mcman.state.json");
    set_modified(&project, ".mcman.state.json", long_ago());

    build(&project).await;

    assert_eq!(project.read(".mcman.state.json"), state);
    assert_eq!(modified(&project, ".mcman.state.json"), long_ago());
}

#[tokio::test]
async fn builds_are_right_without_the_record_of_seen_files() {
    let project = built_twice().await;
    std::fs::remove_file(record_of_seen_files(&project)).expect("removes the record");

    assert_edits_are_kept_and_deletions_undone(&project).await;
}

#[tokio::test]
async fn builds_are_right_when_the_record_of_seen_files_is_garbage() {
    let project = built_twice().await;
    std::fs::write(record_of_seen_files(&project), [0xff, b'{']).expect("writes the record");

    assert_edits_are_kept_and_deletions_undone(&project).await;
}

#[cfg(unix)]
#[tokio::test]
async fn a_file_that_looks_as_it_did_is_not_read_again() {
    let project = built_twice().await;
    claim_another_content(&project, "out/options.txt", 1);
    project.write("options.txt", "fov:80");

    build(&project).await;

    assert_eq!(project.read("out/options.txt"), "fov:90");
}

#[tokio::test]
async fn a_record_of_another_version_is_not_used() {
    let project = built_twice().await;
    claim_another_content(&project, "out/options.txt", 999);
    project.write("options.txt", "fov:80");

    build(&project).await;

    assert_eq!(project.read("out/options.txt"), "fov:80");
}

#[tokio::test]
async fn a_file_as_new_as_the_record_is_read_again() {
    let project = built_twice().await;
    claim_another_content(&project, "out/options.txt", 1);
    File::options()
        .write(true)
        .open(record_of_seen_files(&project))
        .and_then(|record| record.set_modified(long_ago()))
        .expect("sets the time");
    project.write("options.txt", "fov:80");

    build(&project).await;

    assert_eq!(project.read("out/options.txt"), "fov:80");
}

#[tokio::test]
async fn clearing_the_store_removes_the_record_of_seen_files() {
    let project = built_twice().await;

    Store::clear(project.path("store"))
        .await
        .expect("clears the store");

    assert!(!project.path("store/seen").exists());
}
