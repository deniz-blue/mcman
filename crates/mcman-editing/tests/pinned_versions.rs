mod common;

use common::diagnostics::{error_code, help_of};
use mcman_edit::{kdl::KdlPack, PackDocument};
use mcman_editing::{
    lookup::{look_up, EntryKey},
    open::open_pack,
};
use mcman_ops::convert::pack_file::PackFile;
use mcman_output::TaskReporter;
use mcman_resolve::{project::Project, reuse::LockfileReuse, update::update_lockfile};
use mcman_test_support::{fake_server::FakeServer, scratch_project::ScratchProject};
use miette::Result;

const PROJECTS: &str = r#"[{"id":"AANobbMI","slug":"sodium","title":"Sodium","description":"","client_side":"required","server_side":"unsupported","game_versions":[],"loaders":[],"versions":[]},{"id":"gvQqBUqZ","slug":"lithium","title":"Lithium","description":"","client_side":"optional","server_side":"optional","game_versions":[],"loaders":[],"versions":[]}]"#;
const BOTH_VERSIONS: &str = r#"[{"id":"SodOld13","project_id":"AANobbMI","name":"Sodium","version_number":"0.8.13","version_type":"release","date_published":"2026-08-28T10:00:00Z","game_versions":["1.21.1"],"loaders":["fabric"],"files":[{"url":"{server}/sodium.jar","filename":"sodium-0.8.13.jar","primary":true,"size":9,"hashes":{"sha1":"01c56e3ae46c962debe4976038d5ba38d1e61ef7","sha512":"29e1467e4d10fbfc5904c8cad0b6095c72f9b0b2742d593b596306172f96ef28071b4290550a6e56e4831316f750a62d93b3764c79ed680177f11d11b5350951"}}],"dependencies":[]},{"id":"LitOld15","project_id":"gvQqBUqZ","name":"Lithium","version_number":"0.15.0","version_type":"release","date_published":"2026-08-28T10:00:00Z","game_versions":["1.21.1"],"loaders":["fabric"],"files":[{"url":"{server}/lithium.jar","filename":"lithium-0.15.0.jar","primary":true,"size":9,"hashes":{"sha1":"01c56e3ae46c962debe4976038d5ba38d1e61ef7","sha512":"29e1467e4d10fbfc5904c8cad0b6095c72f9b0b2742d593b596306172f96ef28071b4290550a6e56e4831316f750a62d93b3764c79ed680177f11d11b5350951"}}],"dependencies":[]}]"#;
const SODIUM_VERSIONS: &str = r#"[{"id":"SodOld13","project_id":"AANobbMI","name":"Sodium","version_number":"0.8.13","version_type":"release","date_published":"2026-08-28T10:00:00Z","game_versions":["1.21.1"],"loaders":["fabric"],"files":[{"url":"{server}/sodium.jar","filename":"sodium-0.8.13.jar","primary":true,"size":9,"hashes":{"sha1":"01c56e3ae46c962debe4976038d5ba38d1e61ef7","sha512":"29e1467e4d10fbfc5904c8cad0b6095c72f9b0b2742d593b596306172f96ef28071b4290550a6e56e4831316f750a62d93b3764c79ed680177f11d11b5350951"}}],"dependencies":[]}]"#;

const WITH_A_BETA: &str = r#"[{"id":"SodBet14","project_id":"AANobbMI","name":"Sodium","version_number":"0.9.0-beta","version_type":"beta","date_published":"2026-09-28T10:00:00Z","game_versions":["1.21.1"],"loaders":["fabric"],"files":[{"url":"{server}/sodium.jar","filename":"sodium-0.9.0-beta.jar","primary":true,"size":9,"hashes":{"sha1":"01c56e3ae46c962debe4976038d5ba38d1e61ef7","sha512":"29e1467e4d10fbfc5904c8cad0b6095c72f9b0b2742d593b596306172f96ef28071b4290550a6e56e4831316f750a62d93b3764c79ed680177f11d11b5350951"}}],"dependencies":[]},{"id":"SodOld13","project_id":"AANobbMI","name":"Sodium","version_number":"0.8.13","version_type":"release","date_published":"2026-08-28T10:00:00Z","game_versions":["1.21.1"],"loaders":["fabric"],"files":[{"url":"{server}/sodium.jar","filename":"sodium-0.8.13.jar","primary":true,"size":9,"hashes":{"sha1":"01c56e3ae46c962debe4976038d5ba38d1e61ef7","sha512":"29e1467e4d10fbfc5904c8cad0b6095c72f9b0b2742d593b596306172f96ef28071b4290550a6e56e4831316f750a62d93b3764c79ed680177f11d11b5350951"}}],"dependencies":[]}]"#;

fn with_a_beta() -> FakeServer {
    FakeServer::start([
        ("/v2/projects", PROJECTS),
        ("/v2/project/sodium/version", WITH_A_BETA),
    ])
}

fn modrinth() -> FakeServer {
    FakeServer::start([
        ("/v2/projects", PROJECTS),
        ("/v2/versions", BOTH_VERSIONS),
        ("/v2/project/sodium/version", SODIUM_VERSIONS),
    ])
}

fn manifest_using(uses: &str) -> String {
    format!(
        "platform minecraft version=\"1.21.1\"\nplatform fabric loader=\"0.16.10\"\n{uses}\ntarget \"out\" path=\"./out\"\n"
    )
}

async fn lock(uses: &str, server: &FakeServer) -> (ScratchProject, Result<()>) {
    let scratch = ScratchProject::new(&manifest_using(uses));
    let mut context = scratch.context().await;
    context.api_urls.modrinth = server.url.clone();
    let project = Project::load(scratch.path("mcman.kdl"))
        .await
        .expect("the manifest loads");
    let update = update_lockfile(
        &context,
        &project,
        &LockfileReuse::Prefer,
        &TaskReporter::open(),
    )
    .await;

    (
        scratch,
        update.and_then(|update| update.broken.into_all_errors()),
    )
}

fn asked(server: &FakeServer) -> Vec<String> {
    let mut paths: Vec<String> = server
        .requests()
        .iter()
        .map(|request| request.split('?').next().unwrap_or(request).to_owned())
        .collect();
    paths.sort_unstable();

    paths
}

#[tokio::test]
async fn versions_pinned_by_id_are_looked_up_in_one_request() {
    let server = modrinth();

    let (scratch, locked) = lock(
        "use modrinth sodium version=SodOld13\nuse modrinth lithium version=LitOld15",
        &server,
    )
    .await;

    locked.expect("both are locked");
    assert_eq!(asked(&server), ["/v2/projects", "/v2/versions"]);
    let lockfile = scratch.read("mcman.lock");
    assert!(
        lockfile.contains("sodium-0.8.13.jar") && lockfile.contains("lithium-0.15.0.jar"),
        "{lockfile}"
    );
}

#[tokio::test]
async fn a_version_pinned_by_its_number_is_found_in_the_list_of_the_project() {
    let server = modrinth();

    let (_, locked) = lock("use modrinth sodium version=\"0.8.13\"", &server).await;

    locked.expect("it is locked");
    assert_eq!(
        asked(&server),
        ["/v2/project/sodium/version", "/v2/projects"]
    );
}

#[tokio::test]
async fn a_version_of_another_project_is_refused() {
    let server = modrinth();

    let (_, locked) = lock("use modrinth sodium version=LitOld15", &server).await;

    let report = locked.expect_err("it is not Sodium's");
    assert_eq!(error_code(&report), "mcman::no_matching_version");
}

#[tokio::test]
async fn a_channel_says_how_early_a_version_may_be() {
    for (uses, file) in [
        ("use modrinth sodium", "sodium-0.8.13.jar"),
        ("use modrinth sodium channel=beta", "sodium-0.9.0-beta.jar"),
    ] {
        let (scratch, locked) = lock(uses, &with_a_beta()).await;

        locked.expect("it is locked");
        let lockfile = scratch.read("mcman.lock");
        assert!(lockfile.contains(file), "{uses}: {lockfile}");
        assert!(!lockfile.contains("channel="), "{uses}: {lockfile}");
    }
}

#[tokio::test]
async fn beta_written_as_a_version_is_looked_up_by_that_name() {
    let (_, locked) = lock("use modrinth sodium version=beta", &with_a_beta()).await;

    let report = locked.expect_err("no version is called beta");
    assert_eq!(error_code(&report), "mcman::no_matching_version");
    assert_eq!(
        help_of(&report),
        "Write `channel=beta` instead of `version=beta`."
    );
}

async fn asked_for_newer(locked_as: &str, written_as: &str) -> String {
    let server = FakeServer::start([
        ("/v2/projects", PROJECTS),
        ("/v2/versions", WITH_A_BETA),
        ("/v2/project/sodium/version", WITH_A_BETA),
        ("/v2/version_files/update", "{}"),
    ]);
    let (scratch, locked) = lock(locked_as, &server).await;
    locked.expect("it is locked");
    scratch.write("mcman.kdl", &manifest_using(written_as));
    let mut context = scratch.context().await;
    context.api_urls.modrinth = server.url.clone();
    let open = open_pack(PackFile::Manifest(scratch.path("mcman.kdl"))).expect("it opens");
    let mut entries = open.document.entries();
    open.locked.fill(&mut entries);

    look_up(&context, &open.document.header(), &entries)
        .await
        .expect("it is looked up");

    server.bodies_sent_to("/v2/version_files/update").concat()
}

#[tokio::test]
async fn newer_versions_are_asked_for_in_the_channel_that_is_written() {
    for (locked_as, written_as, types) in [
        (
            "use modrinth sodium",
            "use modrinth sodium channel=beta",
            r#""version_types":["release","beta"]"#,
        ),
        (
            "use modrinth sodium channel=beta",
            "use modrinth sodium",
            r#""version_types":["release"]"#,
        ),
        (
            "use modrinth sodium version=SodBet14",
            "use modrinth sodium version=SodBet14",
            r#""version_types":["release","beta"]"#,
        ),
    ] {
        let asked = asked_for_newer(locked_as, written_as).await;

        assert!(asked.contains(types), "{written_as}: {asked}");
    }
}

#[test]
fn another_channel_is_looked_up_again() {
    let key = |uses: &str| {
        let pack = KdlPack::parse("mcman.kdl".into(), "pack".into(), manifest_using(uses))
            .expect("it parses");
        let entries = pack.entries();

        entries
            .iter()
            .find_map(|entry| EntryKey::of(entry, None))
            .expect("a mod")
    };

    assert_ne!(
        key("use modrinth sodium"),
        key("use modrinth sodium channel=beta")
    );
}
