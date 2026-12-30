mod common;

use common::building::build_all;
use mcman_modpack::unsup::{
    UnsupBootstrap, UnsupChange, UnsupEnv, UnsupManifest, UnsupUpdate, UnsupVersion,
};
use mcman_resolve::reuse::LockfileReuse;
use mcman_test_support::{fake_server::FakeServer, scratch_project::ScratchProject};

const BOTH: [UnsupEnv; 2] = [UnsupEnv::Client, UnsupEnv::Server];

async fn build(project: &ScratchProject) {
    build_all(project, LockfileReuse::Prefer)
        .await
        .expect("the build");
}

fn bootstrap(project: &ScratchProject) -> UnsupBootstrap {
    serde_json::from_str(&project.read("out/bootstrap.json")).expect("a bootstrap manifest")
}

fn current_version(project: &ScratchProject) -> UnsupVersion {
    let manifest: UnsupManifest =
        serde_json::from_str(&project.read("out/manifest.json")).expect("a root manifest");

    manifest.versions.current
}

fn changes(project: &ScratchProject, code: u32) -> Vec<UnsupChange> {
    let update: UnsupUpdate =
        serde_json::from_str(&project.read(&format!("out/versions/{code}.json")))
            .expect("an update manifest");

    update.changes
}

#[tokio::test]
async fn an_unsup_target_lists_downloads_by_url_and_local_files_as_blobs() {
    let server = FakeServer::start([("/x.jar", "jar bytes")]);
    let project = ScratchProject::new(&format!(
        r#"
meta name="My Pack" version="1.0.0"
use download "{url}/x.jar" meta:side=server
use file "./a.txt"
target "pack" path="./out" type=unsup
"#,
        url = server.url
    ));
    project.write("a.txt", "hello");

    build(&project).await;

    let files = bootstrap(&project).files;
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["a.txt", "x.jar"]);
    assert_eq!(files[0].url, None);
    assert_eq!(files[0].envs, BOTH);
    assert_eq!(
        files[0].hash,
        "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
    );
    assert_eq!(files[0].size, 5);
    assert_eq!(
        project
            .read("out/blobs/2c/2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"),
        "hello"
    );
    assert_eq!(files[1].url, Some(format!("{}/x.jar", server.url)));
    assert_eq!(files[1].envs, [UnsupEnv::Server]);
    assert!(project
        .read("out/manifest.json")
        .contains(r#""name": "My Pack""#));
    assert_eq!(
        current_version(&project),
        UnsupVersion {
            name: "1.0.0".to_owned(),
            code: 1
        }
    );
}

#[tokio::test]
async fn an_unsup_target_adds_a_version_for_each_change_and_keeps_the_earlier_ones() {
    let project = ScratchProject::new(
        r#"
use file "./a.txt"
use file "./b.txt"
target "pack" path="./out" type=unsup
"#,
    );
    project.write("a.txt", "one");
    project.write("b.txt", "stays");

    build(&project).await;
    build(&project).await;
    assert_eq!(current_version(&project).code, 1);
    assert!(!project.path("out/versions").exists());

    project.write("a.txt", "three");
    build(&project).await;
    assert_eq!(current_version(&project).code, 2);
    let changed = changes(&project, 2);
    assert_eq!(changed.len(), 1);
    assert_eq!(changed[0].path, "a.txt");
    assert_eq!((changed[0].from_size, changed[0].to_size), (3, 5));
    assert_eq!(changed[0].envs, BOTH);

    build(&project).await;
    assert_eq!(current_version(&project).code, 2);

    project.write(
        "mcman.kdl",
        r#"
use file "./a.txt" meta:side=client
target "pack" path="./out" type=unsup
"#,
    );
    build(&project).await;

    assert_eq!(current_version(&project).code, 3);
    assert_eq!(changes(&project, 2), changed);
    let removed: Vec<(String, u64, Vec<UnsupEnv>)> = changes(&project, 3)
        .into_iter()
        .map(|change| (change.path, change.to_size, change.envs))
        .collect();
    assert_eq!(
        removed,
        [
            ("a.txt".to_owned(), 0, vec![UnsupEnv::Server]),
            ("b.txt".to_owned(), 0, BOTH.to_vec()),
        ]
    );
}

#[tokio::test]
async fn a_missing_unsup_version_stops_the_build() {
    let project = ScratchProject::new(
        r#"
use file "./a.txt"
target "pack" path="./out" type=unsup
"#,
    );
    project.write("a.txt", "one");
    build(&project).await;
    project.write("a.txt", "two");
    build(&project).await;
    std::fs::remove_file(project.path("out/versions/2.json")).expect("removes the update");

    let error = build_all(&project, LockfileReuse::Prefer)
        .await
        .expect_err("the history has a hole");

    let causes: Vec<String> = error.chain().map(ToString::to_string).collect();
    let said = causes.join(": ");
    assert!(said.contains("could not update"), "{said}");
}
