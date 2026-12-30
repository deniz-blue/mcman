mod common;

use common::building::build_all_with;
use std::{fs::File, io::Write};

use mcman_io::{checksum::ChecksumAlgorithm, location::Location};
use mcman_ops::project::manifest_from_pack::ManifestFromPack;
use mcman_output::TaskHandle;
use mcman_resolve::{context::AppContext, reuse::LockfileReuse};
use mcman_test_support::{fake_server::FakeServer, scratch_project::ScratchProject};
use serde_json::json;
use zip::{write::FileOptions, ZipWriter};

const EVERYWHERE: &str = "a mod for both";
const SCREEN: &str = "a mod for players";
const LOOK: &str = "a resource pack";
const ADVENTURE: &str = "a data pack";

fn leaked(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

fn hash(algorithm: ChecksumAlgorithm, contents: &str) -> String {
    algorithm.digest(contents.as_bytes())
}

fn fake_modrinth() -> FakeServer {
    let project = json!({
        "id": "PROJ0001", "slug": "adventure", "title": "Adventure", "description": "",
        "client_side": "optional", "server_side": "required",
        "game_versions": [], "loaders": [], "versions": [],
    });
    let version = json!({
        "id": "VERS0001", "project_id": "PROJ0001", "name": "1", "version_number": "1",
        "version_type": "release", "date_published": "2026-01-01T00:00:00Z",
        "game_versions": ["1.21.1"], "loaders": ["datapack"], "dependencies": [],
        "files": [{
            "url": "{server}/adventure.zip", "filename": "Adventure 1.zip", "primary": true,
            "size": ADVENTURE.len(),
            "hashes": {
                "sha1": hash(ChecksumAlgorithm::Sha1, ADVENTURE),
                "sha512": hash(ChecksumAlgorithm::Sha512, ADVENTURE),
            },
        }],
    });

    let by_hash = json!({ hash(ChecksumAlgorithm::Sha512, ADVENTURE): version });

    FakeServer::start([
        ("/v2/projects", leaked(json!([project]).to_string())),
        ("/v2/versions", leaked(json!([version]).to_string())),
        ("/v2/version_files", leaked(by_hash.to_string())),
        ("/everywhere.jar", EVERYWHERE),
        ("/screen.jar", SCREEN),
        ("/look.zip", LOOK),
        ("/adventure.zip", ADVENTURE),
    ])
}

fn write_mrpack(project: &ScratchProject, server: &str) {
    let file = |path: &str, url: String, contents: &str, server_side: &str| {
        json!({
            "path": path, "downloads": [url], "fileSize": contents.len(),
            "env": { "client": "required", "server": server_side },
            "hashes": {
                "sha1": hash(ChecksumAlgorithm::Sha1, contents),
                "sha512": hash(ChecksumAlgorithm::Sha512, contents),
            },
        })
    };
    let index = json!({
        "formatVersion": 1, "game": "minecraft", "name": "Pack", "versionId": "1.0.0",
        "dependencies": { "minecraft": "1.21.1", "fabric-loader": "0.16.10" },
        "files": [
            file("mods/everywhere.jar", format!("{server}/everywhere.jar"), EVERYWHERE, "required"),
            file("mods/screen.jar", format!("{server}/screen.jar"), SCREEN, "unsupported"),
            file("resourcepacks/look.zip", format!("{server}/look.zip"), LOOK, "unsupported"),
            file("datapack/Adventure 1.zip", format!("{server}/adventure.zip"), ADVENTURE, "required"),
        ],
    });

    let archive = File::create(project.path("pack.mrpack")).expect("the archive");
    let mut zip = ZipWriter::new(archive);
    for (name, contents) in [
        ("modrinth.index.json", index.to_string()),
        ("overrides/config/a.toml", "a=1\n".to_owned()),
    ] {
        zip.start_file(name, FileOptions::default())
            .expect("a file");
        zip.write_all(contents.as_bytes()).expect("written");
    }
    zip.finish().expect("a zip");
}

async fn import(project: &ScratchProject, context: &AppContext, pack: &str) -> String {
    let made = ManifestFromPack::read(
        context,
        &Location::Path(project.path("mcman.kdl")),
        &Location::Path(project.path(pack)),
        &TaskHandle::silent(),
    )
    .await
    .expect("the manifest");
    for file in &made.loose_files {
        let destination = project.path("").join(file.path.as_path());
        context
            .store
            .objects()
            .copy(&file.object.key, &destination)
            .await
            .expect("copied beside the manifest");
    }

    made.manifest
}

#[tokio::test]
async fn a_server_built_from_an_imported_mrpack_has_each_file_where_the_pack_put_it() {
    let server = fake_modrinth();
    let project = ScratchProject::new("");
    write_mrpack(&project, &server.url);
    let mut context = project.context().await;
    context.api_urls.modrinth = server.url.clone();

    let manifest = import(&project, &context, "pack.mrpack").await;
    project.write(
        "mcman.kdl",
        &format!("{manifest}\ntarget server path=\"./out/server\" type=server\n"),
    );
    build_all_with(&project, &context, LockfileReuse::Prefer)
        .await
        .expect("the build");

    for kept in [
        "mods/everywhere.jar",
        "datapack/Adventure 1.zip",
        "config/a.toml",
    ] {
        assert!(project.path("out/server").join(kept).is_file(), "{kept}");
    }
    for left_out in ["mods/screen.jar", "resourcepacks/look.zip"] {
        let path = project.path("out/server").join(left_out);
        assert!(!path.exists(), "{left_out}\n{manifest}");
    }
}

#[tokio::test]
async fn resource_packs_and_shaders_of_a_packwiz_pack_are_imported() {
    let project = ScratchProject::new("");
    let metafile = |name: &str| {
        format!(
            "name = \"{name}\"\nfilename = \"{name}.zip\"\n\n[download]\nurl = \"https://example.com/{name}.zip\"\nhash-format = \"sha256\"\nhash = \"{}\"\n",
            hash(ChecksumAlgorithm::Sha256, name)
        )
    };
    let mut index = "hash-format = \"sha256\"\n".to_owned();
    for (path, name) in [
        ("resourcepacks/fresh.pw.toml", "fresh"),
        ("shaderpacks/shade.pw.toml", "shade"),
        ("config/paxi/resourcepacks/inner.pw.toml", "inner"),
    ] {
        let text = metafile(name);
        index.push_str(&format!(
            "\n[[files]]\nfile = \"{path}\"\nhash = \"{}\"\nmetafile = true\n",
            hash(ChecksumAlgorithm::Sha256, &text)
        ));
        project.write(&format!("source/{path}"), &text);
    }
    project.write("source/index.toml", &index);
    project.write(
        "source/pack.toml",
        &format!(
            "name = \"Source\"\npack-format = \"packwiz:1.1.0\"\n[index]\nfile = \"index.toml\"\nhash-format = \"sha256\"\nhash = \"{}\"\n[versions]\nminecraft = \"1.20.1\"\nfabric = \"0.15.0\"\n",
            hash(ChecksumAlgorithm::Sha256, &index)
        ),
    );
    let context = project.context().await;

    let manifest = import(&project, &context, "source/pack.toml").await;

    for (folder, name) in [
        ("resourcepacks", "fresh"),
        ("shaderpacks", "shade"),
        ("config/paxi/resourcepacks", "inner"),
    ] {
        let listed = format!("https://example.com/{name}.zip");
        let inside = manifest
            .split(&format!("dir {folder} {{"))
            .nth(1)
            .or_else(|| manifest.split(&format!("dir \"{folder}\" {{")).nth(1))
            .and_then(|after| after.split('}').next());
        assert!(
            inside.is_some_and(|inside| inside.contains(&listed)),
            "{listed} is not in `dir {folder}`:\n{manifest}"
        );
    }
}
