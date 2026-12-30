mod common;

use common::building::{build_all, build_all_with};
use std::{fs::File, io::Write};

use common::diagnostics::error_code;
use mcman_io::checksum::ChecksumAlgorithm;
use mcman_model::manifest::Manifest;
use mcman_resolve::reuse::LockfileReuse;
use mcman_test_support::{fake_server::FakeServer, scratch_project::ScratchProject};
use miette::Report;
use serde_json::json;
use zip::{write::FileOptions, ZipWriter};

const SODIUM: &str = "sodium bytes";
const LITHIUM: &str = "lithium bytes";

fn leaked(text: &impl ToString) -> &'static str {
    Box::leak(text.to_string().into_boxed_str())
}

fn modrinth() -> FakeServer {
    let version = json!({
        "id": "VERSION1",
        "project_id": "SODIUM01",
        "name": "Sodium",
        "version_number": "1",
        "version_type": "release",
        "date_published": "2026-01-01T00:00:00Z",
        "game_versions": ["1.21.1"],
        "loaders": ["fabric"],
        "files": [],
        "dependencies": [],
    });
    let mut versions_by_hash = serde_json::Map::new();
    versions_by_hash.insert(ChecksumAlgorithm::Sha512.digest(SODIUM.as_bytes()), version);
    let sodium = json!({
        "id": "SODIUM01",
        "slug": "sodium",
        "project_type": "mod",
        "title": "Sodium",
        "description": "",
        "client_side": "required",
        "server_side": "optional",
        "game_versions": [],
        "loaders": [],
        "versions": [],
    });

    FakeServer::start([
        ("/sodium.jar", SODIUM),
        ("/lithium.jar", LITHIUM),
        ("/v2/projects", leaked(&json!([sodium]))),
        (
            "/v2/version_files",
            leaked(&serde_json::Value::Object(versions_by_hash)),
        ),
    ])
}

fn write_zip(project: &ScratchProject, name: &str, entries: &[(&str, String)]) {
    let file = File::create(project.path(name)).expect("creates the pack");
    let mut zip = ZipWriter::new(file);

    for (entry, contents) in entries {
        zip.start_file(*entry, FileOptions::default())
            .expect("an entry");
        zip.write_all(contents.as_bytes()).expect("writes it");
    }
    zip.finish().expect("closes the pack");
}

fn write_mrpack(project: &ScratchProject, server: &FakeServer) {
    let listed = |name: &str, bytes: &str| {
        json!({
            "path": format!("mods/{name}.jar"),
            "hashes": {
                "sha1": ChecksumAlgorithm::Sha1.digest(bytes.as_bytes()),
                "sha512": ChecksumAlgorithm::Sha512.digest(bytes.as_bytes()),
            },
            "downloads": [format!("{}/{name}.jar", server.url)],
            "fileSize": bytes.len(),
        })
    };
    let index = json!({
        "formatVersion": 1,
        "game": "minecraft",
        "versionId": "1",
        "name": "Theirs",
        "files": [listed("sodium", SODIUM), listed("lithium", LITHIUM)],
        "dependencies": { "minecraft": "1.21.1" },
    });

    write_zip(
        project,
        "pack.mrpack",
        &[
            ("modrinth.index.json", index.to_string()),
            ("overrides/config/sodium-options.json", "{}".to_owned()),
            ("overrides/config/other.toml", "a = 1\n".to_owned()),
        ],
    );
}

async fn build(manifest: &str) -> (ScratchProject, FakeServer, Result<(), Report>) {
    let server = modrinth();
    let project = ScratchProject::new(manifest);
    write_mrpack(&project, &server);
    let mut context = project.context().await;
    context.api_urls.modrinth = server.url.clone();
    let built = build_all_with(&project, &context, LockfileReuse::Prefer).await;

    (project, server, built)
}

async fn refusal(manifest: &str) -> (String, String) {
    let (_, _, built) = build(manifest).await;
    let report = built.expect_err("the build is refused");

    (error_code(&report), format!("{report:?}"))
}

#[tokio::test]
async fn what_an_include_excludes_is_left_out_and_stays_out() {
    let (project, _server, built) = build(
        r#"
platform minecraft version="1.21.1"
include mrpack "./pack.mrpack" {
    exclude modrinth sodium
    exclude file "config/sodium*"
}
target out path="./out" type=files
"#,
    )
    .await;
    built.expect("the build");

    assert_eq!(project.read("out/mods/lithium.jar"), LITHIUM);
    assert_eq!(project.read("out/config/other.toml"), "a = 1\n");
    assert!(!project.path("out/mods/sodium.jar").exists());
    assert!(!project.path("out/config/sodium-options.json").exists());
    let lockfile = project.read("mcman.lock");
    assert!(lockfile.contains("exclude modrinth sodium"), "{lockfile}");

    build_all(&project, LockfileReuse::Only)
        .await
        .expect("the lockfile holds it");
}

#[tokio::test]
async fn an_exclude_that_matches_nothing_is_refused() {
    let (code, _) = refusal(
        r#"
platform minecraft version="1.21.1"
include mrpack "./pack.mrpack" {
    exclude file "config/nothing*"
}
target out path="./out" type=files
"#,
    )
    .await;

    assert_eq!(code, "mcman::excluded_nothing");
}

#[tokio::test]
async fn a_pack_of_another_format_is_named() {
    let project = ScratchProject::new(
        r#"
platform minecraft version="1.21.1"
include mrpack "./pack.zip"
target out path="./out" type=files
"#,
    );
    let manifest = json!({
        "manifestType": "minecraftModpack",
        "manifestVersion": 1,
        "name": "Theirs",
        "version": "1",
        "author": "someone",
        "minecraft": { "version": "1.21.1", "modLoaders": [] },
        "files": [],
        "overrides": "overrides",
    });
    write_zip(
        &project,
        "pack.zip",
        &[("manifest.json", manifest.to_string())],
    );

    let report = build_all(&project, LockfileReuse::Prefer)
        .await
        .expect_err("the build is refused");

    assert_eq!(error_code(&report), "mcman::another_pack_format");
    let message = format!("{report:?}");
    assert!(
        message.contains("this is a CurseForge pack, not an mrpack"),
        "{message}"
    );
}

#[tokio::test]
async fn a_use_names_the_pack_and_is_locked() {
    let (project, _server, built) = build(
        r#"
platform minecraft version="1.21.1"
include mrpack {
    use file "./pack.mrpack"
}
target out path="./out" type=files
"#,
    )
    .await;
    built.expect("the build");

    assert_eq!(project.read("out/mods/lithium.jar"), LITHIUM);
    let lockfile = project.read("mcman.lock");
    assert!(lockfile.contains("use file"), "{lockfile}");

    build_all(&project, LockfileReuse::Only)
        .await
        .expect("the lockfile holds it");
}

#[tokio::test]
async fn a_used_project_has_to_be_a_modpack() {
    let (code, _) = refusal(
        r#"
platform minecraft version="1.21.1"
platform fabric
include mrpack {
    use modrinth sodium
}
target out path="./out" type=files
"#,
    )
    .await;

    assert_eq!(code, "mcman::not_a_modpack");
}

#[test]
fn an_include_takes_its_pack_from_one_place() {
    for (manifest, reason) in [
        ("include mrpack", "needs a path, a URL or a `use`"),
        (
            "include mrpack \"./x.mrpack\" {\n    use modrinth season\n}",
            "not both",
        ),
        (
            "include mrpack {\n    use modrinth one\n    use modrinth two\n}",
            "takes one `use`",
        ),
        (
            "include mrpack {\n    use modrinth season meta:side=server\n}",
            "meta:side",
        ),
    ] {
        let message = format!("{:?}", Manifest::read_text(manifest).errors);

        assert!(message.contains(reason), "{manifest}: {message}");
    }
}
