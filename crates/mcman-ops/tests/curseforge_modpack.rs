mod common;

use common::building::build_all_with;
use std::{
    fs::File,
    io::{Read, Write},
};

use mcman_io::location::Location;
use mcman_ops::project::manifest_from_pack::ManifestFromPack;
use mcman_output::TaskHandle;
use mcman_resolve::{context::AppContext, reuse::LockfileReuse};
use mcman_test_support::{fake_server::FakeServer, scratch_project::ScratchProject};
use miette::{Diagnostic, Report};
use serde_json::{json, Value};
use zip::{write::FileOptions, ZipArchive, ZipWriter};

const KEY: &str = "test-key";
const JEI: &str = "jei bytes";
const CUSTOM: &str = "custom bytes";
const FILE: &str = r#"{"id":111,"fileName":"jei.jar","fileLength":9,"downloadUrl":"{server}/jei.jar","hashes":[{"value":"d2e83d0cc5c6b51e8a0ec9a0cbbc7cc5cd2b8c0a","algo":1}]}"#;

fn leaked(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

fn fake_curseforge() -> FakeServer {
    let sha1 = mcman_io::checksum::ChecksumAlgorithm::Sha1.digest(JEI.as_bytes());
    let file = FILE.replace("d2e83d0cc5c6b51e8a0ec9a0cbbc7cc5cd2b8c0a", &sha1);
    let project = r#"{"id":238222,"slug":"jei","name":"JEI","classId":6}"#;

    FakeServer::start([
        ("/mods/search", leaked(format!(r#"{{"data":[{project}]}}"#))),
        ("/mods/files", leaked(format!(r#"{{"data":[{file}]}}"#))),
        ("/mods", leaked(format!(r#"{{"data":[{project}]}}"#))),
        (
            "/mods/238222/files/111",
            leaked(format!(r#"{{"data":{file}}}"#)),
        ),
        ("/jei.jar", JEI),
        ("/custom.jar", CUSTOM),
    ])
}

async fn context_for(project: &ScratchProject, api: &str, key: Option<&str>) -> AppContext {
    let mut context = project.context().await;
    context.api_urls.curseforge = api.to_owned();
    context.credentials.curseforge_api_key = key.map(str::to_owned);
    context
}

fn write_pack(project: &ScratchProject) {
    let manifest = json!({
        "minecraft": {
            "version": "1.21.1",
            "modLoaders": [{ "id": "neoforge-21.1.77", "primary": true }]
        },
        "manifestType": "minecraftModpack",
        "manifestVersion": 1,
        "name": "Made Up",
        "version": "2.0",
        "author": "someone",
        "files": [{ "projectID": 238_222, "fileID": 111, "required": true }],
        "overrides": "overrides"
    });
    let file = File::create(project.path("pack.zip")).expect("a zip file");
    let mut zip = ZipWriter::new(file);
    let entries = [
        ("manifest.json", manifest.to_string()),
        ("overrides/config/a.toml", "a = 1\n".to_owned()),
        ("modlist.html", "<ul></ul>".to_owned()),
    ];
    for (name, contents) in entries {
        zip.start_file(name, FileOptions::default())
            .expect("an entry");
        zip.write_all(contents.as_bytes()).expect("its contents");
    }
    zip.finish().expect("the zip");
}

fn code_of_cause(error: &Report) -> String {
    let mut diagnostic: &dyn Diagnostic = error.as_ref();
    while let Some(cause) = diagnostic.diagnostic_source() {
        diagnostic = cause;
    }
    diagnostic
        .code()
        .map(|code| code.to_string())
        .unwrap_or_default()
}

fn entry_of(zip: &mut ZipArchive<File>, name: &str) -> String {
    let mut text = String::new();
    zip.by_name(name)
        .unwrap_or_else(|_| panic!("{name} is in the pack"))
        .read_to_string(&mut text)
        .expect("text");

    text
}

#[tokio::test]
async fn a_curseforge_pack_lists_their_files_and_carries_the_rest() {
    let api = fake_curseforge();
    let project = ScratchProject::new(&format!(
        r#"
platform minecraft version="1.21.1"
platform neoforge loader="21.1.77"
meta name="My Pack" version="1.2.0" author="me"

dir mods {{
    use curseforge jei version="111"
    use download "{url}/custom.jar"
}}
dir config {{
    use file "./notes.toml"
}}

target pack path="./out" type=curseforge
"#,
        url = api.url
    ));
    project.write("notes.toml", "n = 1\n");
    let context = context_for(&project, &api.url, Some(KEY)).await;

    build_all_with(&project, &context, LockfileReuse::Prefer)
        .await
        .expect("the pack builds");

    let written = File::open(project.path("out/pack.zip")).expect("the zip");
    let mut zip = ZipArchive::new(written).expect("a zip");
    let manifest: Value = serde_json::from_str(&entry_of(&mut zip, "manifest.json")).expect("json");
    assert_eq!(
        manifest,
        json!({
            "minecraft": {
                "version": "1.21.1",
                "modLoaders": [{ "id": "neoforge-21.1.77", "primary": true }]
            },
            "manifestType": "minecraftModpack",
            "manifestVersion": 1,
            "name": "My Pack",
            "version": "1.2.0",
            "author": "me",
            "files": [{ "projectID": 238_222, "fileID": 111, "required": true }],
            "overrides": "overrides"
        })
    );
    let mut names: Vec<&str> = zip.file_names().collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "manifest.json",
            "overrides/config/notes.toml",
            "overrides/mods/custom.jar"
        ]
    );
    assert_eq!(entry_of(&mut zip, "overrides/mods/custom.jar"), CUSTOM);
    let lockfile = project.read("mcman.lock");
    assert!(
        lockfile.contains("curseforge:project=238222 curseforge:file=111"),
        "{lockfile}"
    );
}

#[tokio::test]
async fn an_included_curseforge_pack_brings_its_mods_and_files() {
    let api = fake_curseforge();
    let project = ScratchProject::new(
        r#"
platform minecraft version="1.21.1"
platform neoforge loader="21.1.77"
include curseforge "./pack.zip"
target out path="./out"
"#,
    );
    write_pack(&project);
    let context = context_for(&project, &api.url, Some(KEY)).await;

    build_all_with(&project, &context, LockfileReuse::Prefer)
        .await
        .expect("the project builds");

    assert_eq!(project.read("out/mods/jei.jar"), JEI);
    assert_eq!(project.read("out/config/a.toml"), "a = 1\n");
}

#[tokio::test]
async fn excluding_a_slug_leaves_out_the_project_of_any_section() {
    let textures = r#"{"id":238222,"slug":"x","name":"X Textures","classId":12}"#;
    let projects =
        format!(r#"{{"data":[{{"id":1,"slug":"x","name":"X Mod","classId":6}},{textures}]}}"#);
    let sha1 = mcman_io::checksum::ChecksumAlgorithm::Sha1.digest(JEI.as_bytes());
    let file = FILE.replace("d2e83d0cc5c6b51e8a0ec9a0cbbc7cc5cd2b8c0a", &sha1);
    let api = FakeServer::start([
        ("/mods/search", leaked(projects)),
        ("/mods/files", leaked(format!(r#"{{"data":[{file}]}}"#))),
        ("/mods", leaked(format!(r#"{{"data":[{textures}]}}"#))),
        ("/jei.jar", JEI),
    ]);
    let project = ScratchProject::new(
        r#"
platform minecraft version="1.21.1"
platform neoforge loader="21.1.77"
include curseforge "./pack.zip" {
    exclude curseforge x
}
target out path="./out"
"#,
    );
    write_pack(&project);
    let context = context_for(&project, &api.url, Some(KEY)).await;

    build_all_with(&project, &context, LockfileReuse::Prefer)
        .await
        .expect("the project builds");

    assert!(!project.path("out/resourcepacks/jei.jar").exists());
}

#[tokio::test]
async fn an_included_curseforge_slug_is_read_as_a_modpack() {
    let project = ScratchProject::new(
        r#"
platform minecraft version="1.21.1"
platform neoforge loader="21.1.77"
include curseforge {
    use curseforge x
}
target out path="./out"
"#,
    );
    write_pack(&project);
    let pack = std::fs::read(project.path("pack.zip")).expect("the zip");
    let sha1_of = |bytes: &[u8]| mcman_io::checksum::ChecksumAlgorithm::Sha1.digest(bytes);
    let file = |id: u32, name: &str, length: usize, sha1: String| {
        format!(
            r#"{{"id":{id},"fileName":"{name}","fileLength":{length},"downloadUrl":"{{server}}/{name}","releaseType":1,"fileDate":"2026-01-01T00:00:00Z","gameVersions":["1.21.1"],"hashes":[{{"algo":1,"value":"{sha1}"}}]}}"#
        )
    };
    let of_pack = file(55, "pack.zip", pack.len(), sha1_of(&pack));
    let jar = file(11, "jei.jar", JEI.len(), sha1_of(JEI.as_bytes()));
    let the_mod = r#"{"id":1,"slug":"x","name":"X Mod","classId":6}"#;
    let modpack = r#"{"id":5,"slug":"x","name":"X Pack","classId":4471}"#;
    let jei = r#"{"id":238222,"slug":"jei","name":"JEI","classId":6}"#;
    let data = |inside: String| leaked(format!(r#"{{"data":{inside}}}"#));
    let api = FakeServer::start_with_files(
        [
            ("/mods/search", data(format!("[{the_mod},{modpack}]"))),
            ("/mods/1", data(the_mod.to_owned())),
            ("/mods/5", data(modpack.to_owned())),
            ("/mods/1/files", data(format!("[{jar}]"))),
            ("/mods/5/files", data(format!("[{of_pack}]"))),
            (
                "/mods/files",
                data(format!(
                    "[{}]",
                    file(111, "jei.jar", JEI.len(), sha1_of(JEI.as_bytes()))
                )),
            ),
            ("/mods", data(format!("[{jei}]"))),
            ("/jei.jar", JEI),
        ],
        [("/pack.zip", pack)],
    );
    let context = context_for(&project, &api.url, Some(KEY)).await;

    build_all_with(&project, &context, LockfileReuse::Prefer)
        .await
        .expect("the project builds");

    assert_eq!(project.read("out/mods/jei.jar"), JEI);
}

#[tokio::test]
async fn an_included_curseforge_pack_without_a_key_installs_nothing() {
    let api = fake_curseforge();
    let project = ScratchProject::new(
        r#"
platform minecraft version="1.21.1"
include curseforge "./pack.zip"
target out path="./out"
"#,
    );
    write_pack(&project);
    let context = context_for(&project, &api.url, None).await;

    let error = build_all_with(&project, &context, LockfileReuse::Prefer)
        .await
        .expect_err("there is no key");

    assert_eq!(code_of_cause(&error), "mcman::no_curseforge_key");
    assert!(!project.path("out").exists());
    assert!(api.requests().is_empty());
}

#[tokio::test]
async fn a_curseforge_pack_becomes_a_manifest() {
    let api = fake_curseforge();
    let project = ScratchProject::new("");
    write_pack(&project);
    let context = context_for(&project, &api.url, Some(KEY)).await;

    let converted = ManifestFromPack::read(
        &context,
        &Location::Path(project.path("mcman.kdl")),
        &Location::Path(project.path("pack.zip")),
        &TaskHandle::silent(),
    )
    .await
    .expect("the pack converts");

    let manifest = converted.manifest;
    for wanted in [
        "meta name=\"Made Up\" author=someone version=\"2.0\"",
        "platform minecraft version=\"1.21.1\"",
        "platform neoforge loader=\"21.1.77\"",
        "use curseforge jei version=\"111\"",
        "use folder \"./files/config\"",
        "target pack path=\"./out/pack\" type=curseforge",
    ] {
        assert!(manifest.contains(wanted), "{wanted}:\n{manifest}");
    }
    assert_eq!(converted.loose_files.len(), 1);
}
