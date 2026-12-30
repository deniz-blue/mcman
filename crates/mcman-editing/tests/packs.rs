use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::{Cursor, Read, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Child, Command},
};

use mcman_edit::{
    Edit, Entry, EntryId, FileContents, FileRewrite, InsertionPoint, NewAddon, ReleaseFile,
};
use mcman_editing::{
    disk::{list_folder, preview_file, FilePreview},
    lookup::identify_files,
    open::{open_pack, OpenPack},
    save::{plan_save, write_changes, write_pack, LockProblem},
};
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{download::DownloadAddon, modrinth::ModrinthAddon, AddonSource},
    package::source::{curseforge::CurseForgeOrigin, download::Download, modrinth::ModrinthOrigin},
};
use mcman_modpack::kind::ModpackKind;
use mcman_ops::convert::pack_file::{pack_at, PackFile};
use mcman_resolve::{context::AppContext, package_cache::download::record_stored_object};
use mcman_test_support::{fake_server::FakeServer, scratch_project::ScratchProject};
use mcman_types::Side;
use serde_json::{json, Value};
use zip::{write::FileOptions, CompressionMethod, DateTime, ZipArchive, ZipWriter};

const JAR: &str = "PK\u{3}\u{4}a jar";
const NEW_JAR: &str = "PK\u{3}\u{4}a newer jar";
const SHA1: &str = "1111111111111111111111111111111111111111";

fn sha512(of: &str) -> String {
    ChecksumAlgorithm::Sha512.digest(of.as_bytes())
}

fn zip_of(path: &Path, entries: &[(&str, String)]) {
    let mut zip = ZipWriter::new(fs::File::create(path).unwrap());
    zip.set_comment("kept comment");
    for (number, (name, contents)) in entries.iter().enumerate() {
        let method = match number % 2 {
            0 => CompressionMethod::Deflated,
            _ => CompressionMethod::Stored,
        };
        let time = DateTime::from_date_and_time(2020, 1, 2, 3, 4, 6).unwrap();
        let options = FileOptions::default()
            .compression_method(method)
            .last_modified_time(time)
            .unix_permissions(0o755);
        zip.start_file(*name, options).unwrap();
        zip.write_all(contents.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

type Stored = (String, CompressionMethod, u16, Option<u32>, Vec<u8>);

fn stored_in(path: &Path) -> Vec<Stored> {
    let mut archive = ZipArchive::new(fs::File::open(path).unwrap()).unwrap();

    (0..archive.len())
        .map(|index| {
            let mut entry = archive.by_index_raw(index).unwrap();
            let mut compressed = Vec::new();
            entry.read_to_end(&mut compressed).unwrap();

            (
                entry.name().to_owned(),
                entry.compression(),
                entry.last_modified().timepart(),
                entry.unix_mode().map(|mode| mode & 0o777),
                compressed,
            )
        })
        .collect()
}

fn untouched(before: &[Stored], path: &Path, names: &[&str]) {
    let after = stored_in(path);
    for name in names {
        let held = |stored: &[Stored]| stored.iter().find(|entry| entry.0 == *name).cloned();
        assert!(held(before).is_some(), "{name}");
        assert_eq!(held(&after), held(before), "{name}");
    }
}

fn text_in(path: &Path, name: &str) -> String {
    let mut archive = ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    let mut text = String::new();
    archive
        .by_name(name)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();

    text
}

fn json_in(path: &Path, name: &str) -> Value {
    serde_json::from_str(&text_in(path, name)).unwrap()
}

fn opened(path: &Path) -> OpenPack {
    open_pack(pack_at(path).expect("a pack")).expect("opens")
}

async fn save(context: &AppContext, open: &OpenPack) -> miette::Result<()> {
    let plan = plan_save(context, &open.file, open.document.as_ref()).await?;

    write_pack(&open.file, &plan.changes).await
}

fn apply(open: &mut OpenPack, edits: impl IntoIterator<Item = Edit>) {
    for edit in edits {
        open.document.apply(&edit).expect("applies");
    }
}

fn id(id: &str) -> EntryId {
    EntryId(id.to_owned())
}

fn row(open: &OpenPack, wanted: &str) -> Entry {
    Entry::find(&open.document.entries(), &id(wanted))
        .expect(wanted)
        .clone()
}

fn problem_count(open: &OpenPack) -> usize {
    open.document
        .manifest()
        .expect("a manifest")
        .problems()
        .len()
}

fn remove(entry: &str) -> Edit {
    Edit::Remove { id: id(entry) }
}

fn side(entry: &str, side: Side) -> Edit {
    Edit::SetSide {
        id: id(entry),
        side: Some(side),
    }
}

fn set_version(entry: &str, release: ReleaseFile) -> Edit {
    Edit::SetVersion {
        id: id(entry),
        release,
    }
}

fn release(url: String) -> ReleaseFile {
    ReleaseFile {
        version_id: "NewVers1".into(),
        version_number: "2".into(),
        file_name: "sodium-2.jar".into(),
        url,
        sha512: sha512(NEW_JAR),
        sha1: SHA1.into(),
        size: Some(NEW_JAR.len() as u64),
    }
}

fn from_modrinth() -> ReleaseFile {
    release("https://cdn.modrinth.com/data/AANobbMI/versions/NewVers1/sodium-2.jar".to_owned())
}

fn download(name: &str, url: &str) -> Download {
    let checksums = Checksums::new(ChecksumAlgorithm::Sha512, sha512(JAR))
        .unwrap()
        .merge(
            Checksums::new(
                ChecksumAlgorithm::Sha1,
                ChecksumAlgorithm::Sha1.digest(JAR.as_bytes()),
            )
            .unwrap(),
        );

    Download {
        url: url.into(),
        path: RelativePath::parse(&format!("{name}.jar")).unwrap(),
        checksums,
        size: Some(JAR.len() as u64),
        modrinth: None,
        curseforge: None,
    }
}

fn add(folder: &'static str, download: Download) -> Edit {
    let name = download.path.to_string().replace(".jar", "");
    let addon = NewAddon {
        title: name,
        source: AddonSource::Download(DownloadAddon {
            url: download.url.clone(),
            path: download.path.clone(),
            checksums: None,
            size: None,
        }),
        side: Some(Side::Client),
        folder,
        version: None,
        download: Some(download),
    };

    Edit::Add {
        place: InsertionPoint::End,
        addon: Box::new(addon),
    }
}

fn mrpack_files() -> Vec<(&'static str, String)> {
    let index = json!({
        "formatVersion": 1,
        "game": "minecraft",
        "versionId": "1.0",
        "name": "Test",
        "x-unknown": {"keep": [1, 2]},
        "files": [
            {
                "path": "mods/sodium.jar",
                "hashes": {"sha1": SHA1, "sha512": sha512("old")},
                "env": {"client": "required", "server": "unsupported"},
                "downloads": ["https://cdn.modrinth.com/data/AANobbMI/versions/OldVers1/sodium.jar"],
                "fileSize": 10,
                "x-note": "keep me"
            },
            {
                "path": "mods/other.jar",
                "hashes": {"sha1": SHA1, "sha512": sha512("other")},
                "downloads": ["https://example.com/other.jar"],
                "fileSize": 4
            }
        ],
        "dependencies": {"minecraft": "1.21.1", "fabric-loader": "0.16.10"}
    });

    vec![
        (
            "modrinth.index.json",
            serde_json::to_string_pretty(&index).unwrap(),
        ),
        ("overrides/config/a.toml", "a = 1\n".repeat(20)),
        ("client-overrides/config/b.toml", "b = 1\n".into()),
        ("server-overrides/server.properties", "motd=hi\n".into()),
        ("overrides/mods/local.jar", JAR.into()),
    ]
}

const KEPT_OVERRIDES: [&str; 3] = [
    "overrides/config/a.toml",
    "client-overrides/config/b.toml",
    "server-overrides/server.properties",
];

#[tokio::test]
async fn an_mrpack_is_edited_in_place_and_keeps_the_rest() {
    let project = ScratchProject::new("");
    let context = project.context().await;
    let path = project.path("pack.mrpack");
    zip_of(&path, &mrpack_files());
    let bytes = fs::read(&path).unwrap();
    let mut open = opened(&path);
    save(&context, &open).await.unwrap();
    assert_eq!(fs::read(&path).unwrap(), bytes);

    let found = ModrinthAddon::new("AANobbMI", Some("OldVers1".into()));
    open.document
        .identify_files(&HashMap::from([(sha512("old"), found)]));
    assert_eq!(open.document.header().loaders, ["fabric"]);
    assert_eq!(open.document.pack_entry().version, None);
    for (entry, own) in [
        ("mods/sodium.jar", Some(Side::Client)),
        ("client-overrides/config/b.toml", Some(Side::Client)),
        ("server-overrides/server.properties", Some(Side::Server)),
        ("overrides/config/a.toml", None),
    ] {
        assert_eq!(row(&open, entry).meta.side, own, "{entry}");
    }
    assert_eq!(
        row(&open, "mods/sodium.jar").modrinth_version_id(),
        Some("OldVers1")
    );

    let before = stored_in(&path);
    apply(
        &mut open,
        [
            set_version("mods/sodium.jar", from_modrinth()),
            side("mods/sodium-2.jar", Side::Both),
            remove("mods/other.jar"),
            remove("overrides/mods/local.jar"),
            add("mods", download("fresh", "https://example.com/fresh.jar")),
        ],
    );
    save(&context, &open).await.unwrap();

    let index = json_in(&path, "modrinth.index.json");
    assert_eq!(index["x-unknown"], json!({"keep": [1, 2]}));
    assert_eq!(index["files"][0]["x-note"], "keep me");
    assert_eq!(index["files"][0]["path"], "mods/sodium-2.jar");
    assert_eq!(index["files"][0]["fileSize"], NEW_JAR.len());
    assert_eq!(
        index["files"][0]["env"],
        json!({"client": "required", "server": "required"})
    );
    assert_eq!(index["files"][1]["path"], "mods/fresh.jar");
    assert_eq!(index["files"].as_array().unwrap().len(), 2);
    assert!(stored_in(&path)
        .iter()
        .all(|entry| entry.0 != "overrides/mods/local.jar"));
    untouched(&before, &path, &KEPT_OVERRIDES);
    let archive = ZipArchive::new(fs::File::open(&path).unwrap()).unwrap();
    assert_eq!(archive.comment(), b"kept comment");
    assert!(opened(&path).document.changes().is_empty());
}

#[tokio::test]
async fn an_unpacked_mrpack_is_edited_in_its_folder() {
    let project = ScratchProject::new("");
    let context = project.context().await;
    for (path, text) in mrpack_files() {
        project.write(&format!("unpacked/{path}"), &text);
    }
    project.write("unpacked/notes.txt", "mine");
    let mut open = opened(&project.path("unpacked"));

    apply(
        &mut open,
        [remove("overrides/mods/local.jar"), remove("mods/other.jar")],
    );
    save(&context, &open).await.unwrap();

    assert!(!project.path("unpacked/overrides/mods/local.jar").exists());
    let index = project.read("unpacked/modrinth.index.json");
    assert!(
        !index.contains("other.jar") && index.contains("x-note"),
        "{index}"
    );
    assert_eq!(project.read("unpacked/notes.txt"), "mine");
}

fn curseforge_files() -> Vec<(&'static str, String)> {
    let manifest = json!({
        "minecraft": {"version": "1.20.1", "modLoaders": [{"id": "forge-47.2.0", "primary": true}]},
        "manifestType": "minecraftModpack",
        "manifestVersion": 1,
        "name": "Curse",
        "version": "3",
        "x-unknown": true,
        "files": [
            {"projectID": 238_222, "fileID": 100, "required": true, "x-note": "keep me"},
            {"projectID": 306_612, "fileID": 7, "required": false}
        ],
        "overrides": "overrides"
    });
    vec![
        ("manifest.json", manifest.to_string()),
        ("modlist.html", "<ul></ul>".into()),
        ("overrides/mods/local.jar", JAR.into()),
    ]
}

#[tokio::test]
async fn a_curseforge_zip_is_edited_and_carries_other_mods_as_files() {
    let server = FakeServer::start([("/fresh.jar", JAR)]);
    let project = ScratchProject::new("");
    let context = project.context().await;
    let path = project.path("pack.zip");
    zip_of(&path, &curseforge_files());
    let mut open = opened(&path);
    assert_eq!(open.document.header().loaders, ["forge"]);
    assert_eq!(open.document.pack_entry().version, None);
    let listed = row(&open, "project:238222");
    let actions = open.document.actions(&listed);
    assert_eq!((actions.set_side, actions.update), (false, true));
    assert_eq!(listed.version.as_deref(), Some("100"));

    let mut journeymap = download("journeymap", "https://example.com/j.jar");
    journeymap.curseforge = Some(CurseForgeOrigin {
        project_id: 32274,
        project_title: None,
        file_id: 55,
    });
    let before = stored_in(&path);
    let file = ReleaseFile {
        version_id: "200".into(),
        ..from_modrinth()
    };
    apply(
        &mut open,
        [
            set_version("project:238222", file),
            remove("project:306612"),
            add("mods", journeymap),
            add(
                "mods",
                download("fresh", &format!("{}/fresh.jar", server.url)),
            ),
            remove("overrides/mods/local.jar"),
        ],
    );
    save(&context, &open).await.unwrap();

    let written = json_in(&path, "manifest.json");
    assert_eq!(written["x-unknown"], true);
    assert_eq!(
        written["files"],
        json!([
            {"projectID": 238_222, "fileID": 200, "required": true, "x-note": "keep me"},
            {"projectID": 32274, "fileID": 55, "required": true}
        ])
    );
    assert_eq!(text_in(&path, "overrides/mods/fresh.jar"), JAR);
    untouched(&before, &path, &["modlist.html"]);

    let bytes = fs::read(&path).unwrap();
    let mut open = opened(&path);
    let mut gone = download("gone", &format!("{}/gone.jar", server.url));
    gone.checksums = Checksums::new(ChecksumAlgorithm::Sha512, sha512("gone")).unwrap();
    apply(&mut open, [add("mods", gone)]);
    assert!(save(&context, &open).await.is_err());
    assert_eq!(fs::read(&path).unwrap(), bytes);
}

fn packweave_files() -> Vec<(&'static str, String)> {
    let content = json!({
        "name": "Sodium",
        "side": "auto",
        "disabled": false,
        "pinned": false,
        "preferred": "modrinth",
        "sources": {"modrinth": {
            "id": "AANobbMI",
            "versionId": "OldVers1",
            "versionNumber": "1",
            "filename": "sodium.jar",
            "downloadUrl": "https://cdn.modrinth.com/data/AANobbMI/versions/OldVers1/sodium.jar",
            "sha1": SHA1,
            "sha512": sha512("old"),
            "fileSize": 10
        }},
        "clientSide": "required",
        "serverSide": "required",
        "x-note": "keep me"
    });
    let content = format!("{}\n", serde_json::to_string_pretty(&content).unwrap());
    let manifest = json!({
        "name": "Weave",
        "version": "1.0.0",
        "minecraft": "1.21.1",
        "loader": "fabric",
        "loaderVersion": "0.16.10",
        "datapacks": "config/paxi/datapacks",
        "overrideSides": {"config/client.toml": "client"},
        "formatVersion": 1,
        "x-unknown": 4
    });
    let index = json!({"files": [
        {"path": "content/mods/sodium.json", "sha1": ChecksumAlgorithm::Sha1.digest(content.as_bytes())},
        {"path": "overrides/config/client.toml", "sha1": SHA1, "side": "client"}
    ]});

    vec![
        ("modpack.json", manifest.to_string()),
        ("index.json", index.to_string()),
        ("content/mods/sodium.json", content),
        ("overrides/config/client.toml", "x = 1\n".into()),
    ]
}

#[tokio::test]
async fn a_packweave_pack_is_edited_with_its_index() {
    let project = ScratchProject::new("");
    let context = project.context().await;
    for (path, text) in packweave_files() {
        project.write(&format!("weave/{path}"), &text);
    }
    let folder = project.path("weave");
    let mut open = opened(&folder);
    assert_eq!(open.document.pack_entry().version, None);
    assert_eq!(
        row(&open, "overrides/config/client.toml").meta.side,
        Some(Side::Client)
    );

    apply(
        &mut open,
        [
            set_version("content/mods/sodium.json", from_modrinth()),
            side("overrides/config/client.toml", Side::Server),
            add("mods", download("fresh", "https://example.com/fresh.jar")),
            add(
                "datapacks",
                download("terralith", "https://example.com/t.jar"),
            ),
        ],
    );
    let datapack = row(&open, "content/datapacks/terralith.json");
    assert_eq!(datapack.folder, "config/paxi/datapacks");
    save(&context, &open).await.unwrap();

    let parsed = |path: &str| -> Value {
        serde_json::from_str(&project.read(&format!("weave/{path}"))).unwrap()
    };
    let sodium = parsed("content/mods/sodium.json");
    assert_eq!(sodium["x-note"], "keep me");
    assert_eq!(sodium["sources"]["modrinth"]["versionNumber"], "2");
    assert_eq!(parsed("modpack.json")["x-unknown"], 4);
    assert_eq!(
        parsed("modpack.json")["overrideSides"]["config/client.toml"],
        "server"
    );
    for file in parsed("index.json")["files"].as_array().unwrap() {
        let path = file["path"].as_str().unwrap();
        if path.starts_with("content/") {
            let text = project.read(&format!("weave/{path}"));
            assert_eq!(
                file["sha1"],
                ChecksumAlgorithm::Sha1.digest(text.as_bytes())
            );
        }
    }

    let mut open = opened(&folder);
    apply(
        &mut open,
        [
            remove("content/mods/sodium.json"),
            remove("overrides/config/client.toml"),
        ],
    );
    save(&context, &open).await.unwrap();
    assert!(!folder.join("content/mods/sodium.json").exists());
    assert!(!project.read("weave/index.json").contains("sodium"));
    assert!(!project.read("weave/modpack.json").contains("client.toml"));
}

#[tokio::test]
async fn a_zipped_packweave_pack_is_edited_in_place() {
    let project = ScratchProject::new("");
    let context = project.context().await;
    let zipped = project.path("weave.zip");
    zip_of(&zipped, &packweave_files());
    let before = stored_in(&zipped);
    let mut open = opened(&zipped);
    apply(&mut open, [side("content/mods/sodium.json", Side::Server)]);
    save(&context, &open).await.unwrap();
    assert_eq!(
        json_in(&zipped, "content/mods/sodium.json")["side"],
        "server"
    );
    untouched(&before, &zipped, &["modpack.json"]);
}

const PACK_TOML: &str = "name = \"t\"\npack-format = \"packwiz:1.1.0\"\n\n[index]\nfile = \"index.toml\"\nhash-format = \"sha256\"\nhash = \"0\"\n\n[versions]\nminecraft = \"1.21.1\"\n";

fn metafile(name: &str, rest: &str) -> String {
    format!("name = \"{name}\"\nfilename = \"{name}.jar\"\n{rest}\n[download]\nurl = \"u\"\nhash-format = \"sha512\"\nhash = \"h\"\n")
}

fn packwiz(project: &ScratchProject) -> PathBuf {
    let pinned = metafile(
        "pinned",
        "pin = true\n[update.modrinth]\nmod-id = \"AANobbMI\"\nversion = \"OldVers1\"",
    );
    let listed = metafile(
        "listed",
        "[update.curseforge]\nproject-id = 32274\nfile-id = 5",
    );
    let unlisted = metafile("unlisted", "[update.curseforge]\nfile-id = 5");
    for (path, text) in [
        ("pack.toml", PACK_TOML),
        ("index.toml", "hash-format = \"sha256\"\n"),
        ("mods/pinned.pw.toml", &pinned),
        ("mods/listed.pw.toml", &listed),
        ("mods/unlisted.pw.toml", &unlisted),
        ("config/a.toml", "a = 1\n"),
        ("tools/script", "x"),
        (".git/HEAD", "x"),
        (".packwizignore", "tools/\n"),
    ] {
        project.write(&format!("pack/{path}"), text);
    }

    project.path("pack")
}

#[tokio::test]
async fn a_packwiz_pack_is_edited_and_saved_over_what_is_there() {
    let project = ScratchProject::new("");
    let context = project.context().await;
    let folder = packwiz(&project);
    let mut open = opened(&folder);
    let pinned = row(&open, "mods/pinned.pw.toml");
    assert!(pinned.is_pinned() && !open.document.actions(&pinned).update);
    let has_a_project = |entry: &str| row(&open, entry).addon().is_some();
    assert!(has_a_project("mods/listed.pw.toml"));
    assert!(!has_a_project("mods/unlisted.pw.toml"));

    apply(
        &mut open,
        [
            side("mods/listed.pw.toml", Side::Server),
            remove("mods/unlisted.pw.toml"),
        ],
    );
    project.write("pack/config/a.toml", "a = 2\n");
    project.write("pack/pack.toml", &PACK_TOML.replace("\"t\"", "\"u\""));
    save(&context, &open).await.unwrap();

    assert!(project
        .read("pack/mods/listed.pw.toml")
        .contains("side = \"server\""));
    assert!(!folder.join("mods/unlisted.pw.toml").exists());
    assert!(project.read("pack/pack.toml").contains("name = \"u\""));
    let index = project.read("pack/index.toml");
    let edited = ChecksumAlgorithm::Sha256.digest(b"a = 2\n");
    assert!(index.contains(&edited), "{index}");
    assert!(
        ["tools", ".git", "unlisted"]
            .iter()
            .all(|ignored| !index.contains(ignored)),
        "{index}"
    );
}

fn jar(path: &Path, id: &str, name: &str) {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let metadata =
        format!("{{\"schemaVersion\":1,\"id\":\"{id}\",\"name\":\"{name}\",\"version\":\"1.0\"}}");
    zip.start_file(
        "fabric.mod.json",
        FileOptions::default().last_modified_time(DateTime::default()),
    )
    .unwrap();
    zip.write_all(metadata.as_bytes()).unwrap();
    let bytes = zip.finish().unwrap().into_inner();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn instance(project: &ScratchProject, settings: &str) -> PathBuf {
    project.write(
        "instance/instance.cfg",
        &format!("[General]\nInstanceType=OneSix\nname=Mine\n{settings}"),
    );
    project.write(
        "instance/mmc-pack.json",
        r#"{"formatVersion":1,"components":[{"uid":"net.minecraft","version":"1.21.1"},{"uid":"net.fabricmc.fabric-loader","version":"0.16.10"}]}"#,
    );
    let mods = project.path("instance/minecraft/mods");
    jar(&mods.join("indexed.jar"), "indexed", "Indexed");
    jar(&mods.join("unknown.jar"), "unknown", "Unknown Mod");
    jar(&mods.join("off.jar.disabled"), "off", "Turned Off");
    project.write(
        "instance/minecraft/mods/.index/indexed.pw.toml",
        "filename = 'indexed.jar'\nname = 'indexed'\nside = ''\nx-prismlauncher-version-number = '1.0'\n\n[download]\nhash = 'ab'\nhash-format = 'sha512'\nmode = 'url'\nurl = 'https://example.com/indexed.jar'\n\n[update.modrinth]\nmod-id = 'AANobbMI'\nversion = 'OldVers1'\n",
    );
    project.write("instance/minecraft/config/kept.toml", "a = 1\n");

    project.path("instance")
}

const INDEXED: &str = "minecraft/mods/indexed.jar";
const UNKNOWN: &str = "minecraft/mods/unknown.jar";
const OFF: &str = "minecraft/mods/off.jar.disabled";

fn from_a_store(server: &str) -> Download {
    let mut download = download("fresh", &format!("{server}/fresh.jar"));
    download.modrinth = Some(ModrinthOrigin {
        project_id: "P7dR8mSH".into(),
        project_slug: Some("fresh".into()),
        project_title: "Fresh".into(),
        version_id: "FreshVr1".into(),
    });

    download
}

#[tokio::test]
async fn an_instance_is_edited_jar_by_jar() {
    let project = ScratchProject::new("");
    let context = project.context().await;
    let folder = instance(&project, "");
    let server = FakeServer::start([("/new.jar", NEW_JAR), ("/fresh.jar", JAR)]);
    let mut open = opened(&folder);
    assert_eq!(open.document.header().loaders, ["fabric"]);
    assert_eq!(open.document.warning_before_editing(), None);
    let indexed = row(&open, INDEXED);
    assert_eq!(indexed.modrinth().expect("known").id, "AANobbMI");
    let unknown = row(&open, UNKNOWN);
    assert_eq!(
        (unknown.name.as_str(), unknown.version.as_deref()),
        ("Unknown Mod", Some("1.0"))
    );
    assert!(row(&open, OFF).is_disabled);
    let held = fs::read(folder.join("minecraft/mods/unknown.jar")).unwrap();

    apply(
        &mut open,
        [
            set_version(INDEXED, release(format!("{}/new.jar", server.url))),
            add("mods", from_a_store(&server.url)),
            remove(OFF),
        ],
    );
    save(&context, &open).await.unwrap();

    let mods = folder.join("minecraft/mods");
    assert!(!mods.join("indexed.jar").exists() && !mods.join("off.jar.disabled").exists());
    assert_eq!(
        project.read("instance/minecraft/mods/sodium-2.jar"),
        NEW_JAR
    );
    assert_eq!(project.read("instance/minecraft/mods/fresh.jar"), JAR);
    assert_eq!(fs::read(mods.join("unknown.jar")).unwrap(), held);
    assert_eq!(
        project.read("instance/minecraft/config/kept.toml"),
        "a = 1\n"
    );
    let index = project
        .read("instance/minecraft/mods/.index/indexed.pw.toml")
        .replace('"', "'");
    assert!(
        index.contains("NewVers1") && index.contains("x-prismlauncher-version-number = '2'"),
        "{index}"
    );
    let again = opened(&folder);
    assert_eq!(
        row(&again, "minecraft/mods/fresh.jar").modrinth_version_id(),
        Some("FreshVr1")
    );
}

#[tokio::test]
async fn a_jar_gets_named_and_a_download_that_fails_removes_nothing() {
    let project = ScratchProject::new("");
    let context = project.context().await;
    let folder = instance(&project, "");
    let server = FakeServer::start([("/new.jar", NEW_JAR)]);
    let mut open = opened(&folder);
    let found = ModrinthAddon::new("AANobbMI", Some("OldVers1".into()));
    let hashes = open.document.hashes_to_identify();
    open.document.identify_files(
        &hashes
            .into_iter()
            .map(|hash| (hash, found.clone()))
            .collect(),
    );
    let newer = ReleaseFile {
        file_name: "unknown-2.jar".into(),
        ..release(format!("{}/new.jar", server.url))
    };
    apply(&mut open, [set_version(UNKNOWN, newer)]);
    save(&context, &open).await.unwrap();
    assert!(project
        .read("instance/minecraft/mods/.index/unknown-mod.pw.toml")
        .contains("name = \"Unknown Mod\""));

    let mut open = opened(&folder);
    let mut gone = download("gone", &format!("{}/gone.jar", server.url));
    gone.checksums = Checksums::new(ChecksumAlgorithm::Sha512, sha512("gone")).unwrap();
    apply(&mut open, [remove(OFF), add("mods", gone)]);
    assert!(save(&context, &open).await.is_err());
    assert!(folder.join(OFF).is_file());
}

struct Game(Child);

impl Drop for Game {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[tokio::test]
async fn an_instance_is_left_alone_while_something_else_looks_after_it() {
    for settings in [
        "ManagedPack=true\n",
        "PreLaunchCommand=$INST_JAVA -jar packwiz-installer-bootstrap.jar https://x/pack.toml\n",
        "JvmArgs=-javaagent:unsup.jar\n",
    ] {
        let project = ScratchProject::new("");
        let open = opened(&instance(&project, settings));

        assert!(
            open.document.warning_before_editing().is_some(),
            "{settings}"
        );
    }
    let project = ScratchProject::new("");
    let context = project.context().await;
    let folder = instance(&project, "");
    let java = project.path("java");
    std::os::unix::fs::symlink("/bin/sh", &java).unwrap();
    let natives = format!("-Djava.library.path={}", folder.join("natives").display());
    let _game = Game(
        Command::new(&java)
            .args(["-c", "sleep 30; true", &natives])
            .spawn()
            .unwrap(),
    );
    let mut open = opened(&folder);
    apply(&mut open, [remove(UNKNOWN)]);

    let refused = save(&context, &open).await.expect_err("refused");

    assert!(refused.to_string().contains("running"), "{refused}");
    assert!(folder.join("minecraft/mods/unknown.jar").is_file());
}

#[tokio::test]
async fn a_jar_the_store_downloaded_from_modrinth_is_known_offline() {
    let project = ScratchProject::new("");
    let mut context = project.context().await;
    context.api_urls.modrinth = "http://127.0.0.1:1".to_owned();
    let object = context
        .store
        .objects()
        .put_bytes(JAR.as_bytes())
        .await
        .unwrap();
    record_stored_object(
        &context.store,
        &from_a_store("https://example.com"),
        &object,
    )
    .await
    .unwrap();

    let found = identify_files(&context, &[sha512(JAR)]).await.unwrap();

    let known = &found[&sha512(JAR)];
    assert_eq!(
        (known.id.as_str(), known.version.as_deref()),
        ("P7dR8mSH", Some("FreshVr1"))
    );
}

const TWO_LOADERS: &str = r#"platform minecraft version="1.21.1"
group first {
    platform neoforge
    dir mods {
        use modrinth lithium
    }
    target first type=client
}
group second {
    platform fabric
    dir mods {
        use modrinth lithium
    }
    target second type=client
}
"#;

const ONE_LOCKED_FOR_EACH: &str = r#"lock version=1
target first type=client {
    platform neoforge
}
target second type=client {
    platform fabric
}
use modrinth lithium version="1-neoforge" lock:dir=mods lock:targets=first {
    download "https://example.invalid/a.jar" sha1="1111111111111111111111111111111111111111" modrinth:project=p modrinth:slug=lithium modrinth:title=Lithium modrinth:version=a
}
use modrinth lithium version="1-fabric" lock:dir=mods lock:targets=second {
    download "https://example.invalid/b.jar" sha1="2222222222222222222222222222222222222222" modrinth:project=p modrinth:slug=lithium modrinth:title=Lithium modrinth:version=b
}
"#;

#[tokio::test]
async fn a_manifest_opens_with_its_lockfile_and_is_saved_with_it() {
    let project = ScratchProject::new(TWO_LOADERS);
    project.write("mcman.lock", ONE_LOCKED_FOR_EACH);
    let open = opened(&project.path("mcman.kdl"));
    let mut entries = open.document.entries();
    open.locked.fill(&mut entries);
    let lithium_of = |group: usize| {
        let lithium = &entries[group].children[1].children[0];
        lithium.version.clone()
    };
    assert_eq!(lithium_of(1).as_deref(), Some("1-neoforge"));
    assert_eq!(lithium_of(2).as_deref(), Some("1-fabric"));

    let project = ScratchProject::new(
        "use file \"./missing.txt\"\nuse fil \"./typo\"\ntarget files path=\"./out\" type=server\n",
    );
    project.write("there.txt", "there");
    let mut context = project.context().await;
    context.api_urls.modrinth = "http://127.0.0.1:1".to_owned();
    let mut open = opened(&project.path("mcman.kdl"));
    assert_eq!(problem_count(&open), 1);
    let there = NewAddon {
        title: "There".into(),
        source: AddonSource::File(mcman_model::addons::file::FileAddon {
            from: "there.txt".into(),
            path: RelativePath::parse("there.txt").unwrap(),
            url: None,
        }),
        side: None,
        folder: "",
        version: None,
        download: None,
    };
    let add_there = Edit::Add {
        place: InsertionPoint::End,
        addon: Box::new(there),
    };
    let client_only = NewAddon {
        title: "Sodium".into(),
        source: AddonSource::Modrinth(ModrinthAddon::new("sodium", None)),
        side: Some(Side::Client),
        folder: "",
        version: None,
        download: None,
    };
    let add_client_only = Edit::Add {
        place: InsertionPoint::End,
        addon: Box::new(client_only),
    };
    apply(&mut open, [remove("1"), add_there, add_client_only]);
    assert_eq!(problem_count(&open), 0);

    let plan = plan_save(&context, &open.file, open.document.as_ref())
        .await
        .unwrap();

    let Some(LockProblem::EntriesNotLocked(unlocked)) = &plan.lock_problem else {
        panic!("{:?}", plan.lock_problem);
    };
    let unlocked: Vec<&str> = unlocked.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(unlocked, ["missing.txt"]);
    write_pack(&open.file, &plan.changes).await.unwrap();
    assert!(project.read("mcman.lock").contains("there.txt"));
}

fn change(path: &Path, before: Option<&str>) -> FileRewrite {
    FileRewrite {
        path: path.to_owned(),
        before: before.map(FileContents::from),
        after: Some("new".into()),
    }
}

#[tokio::test]
async fn a_save_never_writes_over_what_it_did_not_read() {
    let project = ScratchProject::new("");
    project.write("real", "old");
    project.write("first", "old");
    let link = project.path("link");
    std::os::unix::fs::symlink("real", &link).unwrap();
    write_changes(&[change(&link, Some("old"))]).await.unwrap();
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(project.read("real"), "new");

    let locked = project.path("locked");
    fs::create_dir(&locked).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
    let changes = [
        change(&project.path("first"), Some("old")),
        change(&locked.join("second"), None),
    ];
    assert!(write_changes(&changes).await.is_err());
    assert_eq!(project.read("first"), "old");

    let context = project.context().await;
    let path = project.path("pack.mrpack");
    zip_of(&path, &mrpack_files());
    let mut open = opened(&path);
    apply(&mut open, [remove("overrides/mods/local.jar")]);
    let mut tampered = mrpack_files();
    tampered[4].1 = "PK\u{3}\u{4}another jar".to_owned();
    zip_of(&path, &tampered);
    let bytes = fs::read(&path).unwrap();

    let error = save(&context, &open).await.unwrap_err();

    assert!(error.to_string().contains("changed on disk"), "{error}");
    assert_eq!(fs::read(&path).unwrap(), bytes);
    let folder = packwiz(&project);
    let mut open = opened(&folder);
    apply(&mut open, [remove("mods/listed.pw.toml")]);
    project.write("pack/mods/listed.pw.toml", "changed");
    assert!(save(&context, &open).await.is_err());
    assert_eq!(project.read("pack/pack.toml"), PACK_TOML);
}

#[test]
fn only_a_pack_is_opened() {
    let project = ScratchProject::new("");
    fs::remove_file(project.path("mcman.kdl")).unwrap();
    project.write("web/manifest.json", "{\"name\": \"an app\"}");
    project.write("text.mrpack", "not a zip");
    zip_of(&project.path("files.zip"), &[("a.txt", "a".into())]);
    for path in [
        "web",
        "web/manifest.json",
        "files.zip",
        "text.mrpack",
        "gone",
    ] {
        assert_eq!(pack_at(&project.path(path)), None, "{path}");
    }
    for (path, text) in mrpack_files() {
        project.write(&format!("several/{path}"), &text);
    }
    project.write("several/manifest.json", "{}");
    let folder = project.path("several");
    let mrpack = folder.join("modrinth.index.json");
    assert_eq!(
        pack_at(&folder),
        Some(PackFile::Unpacked(ModpackKind::Mrpack, mrpack))
    );
    project.write("several/mcman.kdl", "");
    assert_eq!(
        pack_at(&folder),
        Some(PackFile::Manifest(folder.join("mcman.kdl")))
    );
}

#[test]
fn what_is_on_disk_is_read_or_said_to_be_missing() {
    let project = ScratchProject::new("");
    let path = project.path("a.jar");
    let mut jar = ZipWriter::new(fs::File::create(&path).unwrap());
    jar.start_file("plugin.yml", FileOptions::default())
        .unwrap();
    jar.write_all(b"name: A\nversion: 2.1 # bumped\n").unwrap();
    jar.finish().unwrap();

    let expected = [("name", "A"), ("version", "2.1"), ("for", "Bukkit plugin")]
        .map(|(name, value)| (name, value.to_owned()));
    assert_eq!(
        preview_file(&path).unwrap(),
        FilePreview::Jar(expected.to_vec())
    );
    let problem = list_folder(&project.path("gone")).unwrap_err();
    assert!(
        problem
            .chain()
            .any(|cause| cause.to_string().contains("No such file")),
        "{problem:?}"
    );
    let entries: BTreeMap<_, _> = list_folder(&project.path(""))
        .unwrap()
        .into_iter()
        .map(|item| (item.name, item.is_folder))
        .collect();
    assert_eq!(entries.get("a.jar"), Some(&false));
}
