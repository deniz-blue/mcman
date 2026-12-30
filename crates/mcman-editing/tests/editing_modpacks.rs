use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

use mcman_edit::{
    Edit, EntryId, InsertionPoint, ModrinthPin, NewAddon, PinnedDownload, ProviderListing,
    ReleaseFile,
};
use mcman_editing::{
    open::{open_pack, OpenPack},
    save::{plan_save, write_pack},
};
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_model::addons::{download::DownloadAddon, AddonSource};
use mcman_modpack::kind::ModpackKind;
use mcman_ops::convert::pack_file::{pack_at, PackFile};
use mcman_resolve::context::AppContext;
use mcman_store::Store;
use mcman_test_support::fake_server::FakeServer;
use mcman_types::Side;
use serde_json::{json, Value};
use tempfile::TempDir;
use zip::{write::FileOptions, CompressionMethod, DateTime, ZipArchive, ZipWriter};

const OLD_SHA1: &str = "1111111111111111111111111111111111111111";
const NEW_SHA1: &str = "2222222222222222222222222222222222222222";
const JAR: &str = "PK\u{3}\u{4}a jar";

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
            .unix_permissions(0o644);
        zip.start_file(*name, options).unwrap();
        zip.write_all(contents.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

#[derive(Debug, PartialEq)]
struct Stored {
    method: CompressionMethod,
    time: (u16, u16),
    compressed: Vec<u8>,
}

fn stored_in(path: &Path) -> BTreeMap<String, Stored> {
    let mut archive = ZipArchive::new(fs::File::open(path).unwrap()).unwrap();

    (0..archive.len())
        .map(|index| {
            let mut entry = archive.by_index_raw(index).unwrap();
            let name = entry.name().to_owned();
            let time = entry.last_modified();
            let method = entry.compression();
            let mut compressed = Vec::new();
            entry.read_to_end(&mut compressed).unwrap();
            let time = (time.datepart(), time.timepart());

            (
                name,
                Stored {
                    method,
                    time,
                    compressed,
                },
            )
        })
        .collect()
}

fn names_in(path: &Path) -> Vec<String> {
    let mut archive = ZipArchive::new(fs::File::open(path).unwrap()).unwrap();

    (0..archive.len())
        .map(|index| archive.by_index(index).unwrap().name().to_owned())
        .collect()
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

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

struct Scratch {
    root: TempDir,
    context: AppContext,
}

impl Scratch {
    async fn new() -> Self {
        let root = TempDir::new().unwrap();
        let store = Store::open(root.path().join("store")).await.unwrap();

        Self {
            context: AppContext::new(Arc::new(store)),
            root,
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.path().join(name)
    }

    async fn save(&self, open: &OpenPack) -> miette::Result<()> {
        let plan = plan_save(&self.context, &open.file, open.document.as_ref()).await?;

        write_pack(&open.file, &plan.changes).await
    }
}

fn opened(path: &Path) -> OpenPack {
    open_pack(pack_at(path).expect("a pack")).expect("opens")
}

fn apply(open: &mut OpenPack, edit: &Edit) {
    open.document.apply(edit).expect("applies");
}

fn id(id: &str) -> EntryId {
    EntryId(id.to_owned())
}

fn release(number: &str) -> ReleaseFile {
    ReleaseFile {
        version_id: "NewVers1".into(),
        version_number: number.into(),
        file_name: format!("sodium-{number}.jar"),
        url: format!(
            "https://cdn.modrinth.com/data/AANobbMI/versions/NewVers1/sodium-{number}.jar"
        ),
        sha512: sha512("new"),
        sha1: NEW_SHA1.into(),
        size: Some(20),
    }
}

fn downloaded(name: &str, url: &str, listing: ProviderListing) -> NewAddon {
    let checksums = Checksums::new(ChecksumAlgorithm::Sha512, sha512(JAR))
        .unwrap()
        .merge(
            Checksums::new(
                ChecksumAlgorithm::Sha1,
                ChecksumAlgorithm::Sha1.digest(JAR.as_bytes()),
            )
            .unwrap(),
        );

    NewAddon {
        name: name.into(),
        title: name.into(),
        source: AddonSource::Download(DownloadAddon {
            url: url.into(),
            path: RelativePath::parse(&format!("{name}.jar")).unwrap(),
            checksums: None,
            size: None,
        }),
        side: Some(Side::Client),
        folder: "mods",
        version: Some("2.0".into()),
        download: Some(PinnedDownload {
            file_name: format!("{name}.jar"),
            url: url.into(),
            checksums,
            size: Some(JAR.len() as u64),
            listing,
        }),
    }
}

fn identify_the_old_sodium(open: &mut OpenPack) {
    let found = ModrinthPin {
        project: "AANobbMI".into(),
        version: "OldVers1".into(),
    };
    open.document
        .identify_files(&HashMap::from([(sha512("old"), found)]));
}

fn names(open: &OpenPack) -> Vec<String> {
    fn walk(entries: &[mcman_edit::Entry], into: &mut Vec<String>) {
        for entry in entries {
            into.push(entry.id.0.clone());
            walk(&entry.children, into);
        }
    }
    let mut ids = Vec::new();
    walk(&open.document.entries(), &mut ids);

    ids
}

fn entry(open: &OpenPack, wanted: &str) -> mcman_edit::Entry {
    mcman_edit::Entry::find(&open.document.entries(), &id(wanted)).expect(wanted)
}

fn mrpack_index() -> String {
    let index = json!({
        "formatVersion": 1,
        "game": "minecraft",
        "versionId": "1.0",
        "name": "Test",
        "x-unknown": {"keep": [1, 2]},
        "files": [
            {
                "path": "mods/sodium.jar",
                "hashes": {"sha1": OLD_SHA1, "sha512": sha512("old")},
                "env": {"client": "required", "server": "unsupported"},
                "downloads": ["https://cdn.modrinth.com/data/AANobbMI/versions/OldVers1/sodium.jar"],
                "fileSize": 10,
                "x-note": "keep me"
            },
            {
                "path": "mods/other.jar",
                "hashes": {"sha1": OLD_SHA1, "sha512": sha512("other")},
                "downloads": ["https://example.com/other.jar"],
                "fileSize": 4
            }
        ],
        "dependencies": {"minecraft": "1.21.1", "fabric-loader": "0.16.10"}
    });

    serde_json::to_string_pretty(&index).unwrap()
}

fn mrpack(path: &Path) {
    zip_of(
        path,
        &[
            ("modrinth.index.json", mrpack_index()),
            ("overrides/config/a.toml", "a = 1\n".repeat(20)),
            ("client-overrides/config/b.toml", "b = 1\n".into()),
            ("server-overrides/server.properties", "motd=hi\n".into()),
            ("overrides/mods/local.jar", JAR.into()),
            ("icon.png", "not really".into()),
        ],
    );
}

#[tokio::test]
async fn an_mrpack_shows_downloads_and_overrides_with_their_sides() {
    let scratch = Scratch::new().await;
    let path = scratch.path("pack.zip");
    mrpack(&path);

    assert_eq!(
        pack_at(&path),
        Some(PackFile::Archive(ModpackKind::Mrpack, path.clone()))
    );
    let mut open = opened(&path);
    assert!(entry(&open, "mods/sodium.jar").modrinth.is_none());
    assert_eq!(
        open.document.hashes_to_identify(),
        [sha512("old"), sha512("other")]
    );
    identify_the_old_sodium(&mut open);
    let header = open.document.header();

    assert_eq!(header.name, "Test");
    assert_eq!(header.minecraft.as_deref(), Some("1.21.1"));
    assert_eq!(header.loaders, ["fabric"]);
    let sodium = entry(&open, "mods/sodium.jar");
    assert_eq!(sodium.side.own, Some(Side::Client));
    let modrinth = sodium.modrinth.unwrap();
    assert_eq!(modrinth.project, "AANobbMI");
    assert_eq!(modrinth.version_id.as_deref(), Some("OldVers1"));
    assert_eq!(
        entry(&open, "client-overrides/config/b.toml").side.own,
        Some(Side::Client)
    );
    assert_eq!(
        entry(&open, "server-overrides/server.properties").side.own,
        Some(Side::Server)
    );
    assert_eq!(entry(&open, "overrides/config/a.toml").side.own, None);
    assert!(names(&open).contains(&"icon.png".to_owned()));
}

#[tokio::test]
async fn an_mrpack_saved_without_a_change_is_not_written() {
    let scratch = Scratch::new().await;
    let path = scratch.path("pack.mrpack");
    mrpack(&path);
    let bytes = fs::read(&path).unwrap();
    let open = opened(&path);

    assert!(open.document.changes().is_empty());
    scratch.save(&open).await.unwrap();
    assert_eq!(fs::read(&path).unwrap(), bytes);
}

fn assert_the_mrpack_index_was_edited(path: &Path) {
    let index = json_in(path, "modrinth.index.json");
    assert_eq!(index["x-unknown"], json!({"keep": [1, 2]}));
    assert_eq!(index["files"][0]["x-note"], "keep me");
    assert_eq!(index["files"][0]["path"], "mods/sodium-2.jar");
    assert_eq!(index["files"][0]["hashes"]["sha1"], NEW_SHA1);
    assert_eq!(index["files"][0]["fileSize"], 20);
    assert_eq!(
        index["files"][0]["env"],
        json!({"client": "required", "server": "required"})
    );
    assert_eq!(index["files"][1]["path"], "mods/fresh.jar");
    assert_eq!(
        index["files"][1]["env"],
        json!({"client": "required", "server": "unsupported"})
    );
    assert_eq!(index["files"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn an_mrpack_edit_keeps_what_it_does_not_touch() {
    let scratch = Scratch::new().await;
    let path = scratch.path("pack.mrpack");
    mrpack(&path);
    let before = stored_in(&path);
    let order = names_in(&path);
    let mut open = opened(&path);
    identify_the_old_sodium(&mut open);

    apply(
        &mut open,
        &Edit::SetVersion {
            id: id("mods/sodium.jar"),
            release: release("2"),
        },
    );
    let updated = entry(&open, "mods/sodium-2.jar").modrinth.expect("known");
    assert_eq!(updated.version_id.as_deref(), Some("NewVers1"));
    apply(
        &mut open,
        &Edit::SetSide {
            id: id("mods/sodium-2.jar"),
            side: Some(Side::Both),
        },
    );
    apply(
        &mut open,
        &Edit::Remove {
            id: id("mods/other.jar"),
        },
    );
    apply(
        &mut open,
        &Edit::Add {
            place: InsertionPoint::End,
            addon: Box::new(downloaded(
                "fresh",
                "https://example.com/fresh.jar",
                ProviderListing::Url,
            )),
        },
    );
    scratch.save(&open).await.unwrap();

    assert_the_mrpack_index_was_edited(&path);
    let after = stored_in(&path);
    assert_eq!(names_in(&path), order);
    for name in order.iter().filter(|name| *name != "modrinth.index.json") {
        assert_eq!(after[name], before[name], "{name}");
    }
    let reopened = opened(&path);
    assert!(names(&reopened).contains(&"mods/fresh.jar".to_owned()));
    assert!(reopened.document.changes().is_empty());
}

#[tokio::test]
async fn an_override_can_be_taken_out_of_an_mrpack() {
    let scratch = Scratch::new().await;
    let path = scratch.path("pack.mrpack");
    mrpack(&path);
    let before = stored_in(&path);
    let mut open = opened(&path);

    apply(
        &mut open,
        &Edit::Remove {
            id: id("overrides/mods/local.jar"),
        },
    );
    scratch.save(&open).await.unwrap();

    let after = stored_in(&path);
    assert!(!after.contains_key("overrides/mods/local.jar"));
    assert_eq!(after.len(), before.len() - 1);
    for (name, stored) in &after {
        assert_eq!(stored, &before[name], "{name}");
    }
}

#[tokio::test]
async fn an_mrpack_changed_on_disk_is_not_written_over() {
    let scratch = Scratch::new().await;
    let path = scratch.path("pack.mrpack");
    mrpack(&path);
    let mut open = opened(&path);
    apply(
        &mut open,
        &Edit::Remove {
            id: id("overrides/mods/local.jar"),
        },
    );
    zip_of(
        &path,
        &[
            ("modrinth.index.json", mrpack_index()),
            ("overrides/mods/local.jar", "PK\u{3}\u{4}another jar".into()),
        ],
    );
    let bytes = fs::read(&path).unwrap();

    let error = scratch.save(&open).await.unwrap_err();

    assert!(error.to_string().contains("changed on disk"), "{error}");
    assert_eq!(fs::read(&path).unwrap(), bytes);
}

#[tokio::test]
async fn an_unpacked_mrpack_is_edited_in_its_folder() {
    let scratch = Scratch::new().await;
    let folder = scratch.path("unpacked");
    write(&folder, "modrinth.index.json", &mrpack_index());
    write(&folder, "overrides/mods/local.jar", JAR);
    write(&folder, "notes.txt", "mine");
    assert_eq!(
        pack_at(&folder),
        Some(PackFile::Unpacked(
            ModpackKind::Mrpack,
            folder.join("modrinth.index.json")
        ))
    );
    let mut open = opened(&folder);

    apply(
        &mut open,
        &Edit::Remove {
            id: id("overrides/mods/local.jar"),
        },
    );
    apply(
        &mut open,
        &Edit::Remove {
            id: id("mods/other.jar"),
        },
    );
    scratch.save(&open).await.unwrap();

    assert!(!folder.join("overrides/mods/local.jar").exists());
    let index = fs::read_to_string(folder.join("modrinth.index.json")).unwrap();
    assert!(
        !index.contains("other.jar") && index.contains("x-note"),
        "{index}"
    );
    assert_eq!(
        fs::read_to_string(folder.join("notes.txt")).unwrap(),
        "mine"
    );
}

fn curseforge_manifest() -> String {
    let manifest = json!({
        "minecraft": {"version": "1.20.1", "modLoaders": [{"id": "forge-47.2.0", "primary": true}]},
        "manifestType": "minecraftModpack",
        "manifestVersion": 1,
        "name": "Curse",
        "version": "3",
        "author": "someone",
        "x-unknown": true,
        "files": [
            {"projectID": 238_222, "fileID": 100, "required": true, "x-note": "keep me"},
            {"projectID": 306_612, "fileID": 7, "required": false}
        ],
        "overrides": "overrides"
    });

    serde_json::to_string_pretty(&manifest).unwrap()
}

fn curseforge(path: &Path) {
    zip_of(
        path,
        &[
            ("manifest.json", curseforge_manifest()),
            ("modlist.html", "<ul></ul>".into()),
            ("overrides/config/a.toml", "a = 1\n".repeat(20)),
            ("overrides/mods/local.jar", JAR.into()),
        ],
    );
}

fn edit_the_curseforge_pack(open: &mut OpenPack, server: &str) {
    apply(
        open,
        &Edit::SetVersion {
            id: id("project:238222"),
            release: ReleaseFile {
                version_id: "200".into(),
                ..release("2")
            },
        },
    );
    apply(
        open,
        &Edit::Remove {
            id: id("project:306612"),
        },
    );
    let listing = ProviderListing::CurseForge {
        project: 32274,
        file: 55,
    };
    apply(
        open,
        &Edit::Add {
            place: InsertionPoint::End,
            addon: Box::new(downloaded(
                "journeymap",
                "https://example.com/j.jar",
                listing,
            )),
        },
    );
    apply(
        open,
        &Edit::Add {
            place: InsertionPoint::End,
            addon: Box::new(downloaded(
                "fresh",
                &format!("{server}/fresh.jar"),
                ProviderListing::Url,
            )),
        },
    );
    apply(
        open,
        &Edit::Remove {
            id: id("overrides/mods/local.jar"),
        },
    );
}

#[tokio::test]
async fn a_curseforge_zip_is_edited_and_carries_other_mods_as_files() {
    let server = FakeServer::start([("/fresh.jar", JAR)]);
    let scratch = Scratch::new().await;
    let path = scratch.path("pack.zip");
    curseforge(&path);
    assert_eq!(
        pack_at(&path),
        Some(PackFile::Archive(ModpackKind::CurseForge, path.clone()))
    );
    let before = stored_in(&path);
    let mut open = opened(&path);
    assert_eq!(open.document.header().loaders, ["forge"]);
    assert!(open.document.side_choices().is_empty());
    assert!(!entry(&open, "project:238222").actions.set_side);
    assert!(entry(&open, "project:238222").actions.update);

    edit_the_curseforge_pack(&mut open, &server.url);
    scratch.save(&open).await.unwrap();

    let manifest = json_in(&path, "manifest.json");
    assert_eq!(manifest["x-unknown"], true);
    assert_eq!(
        manifest["files"],
        json!([
            {"projectID": 238_222, "fileID": 200, "required": true, "x-note": "keep me"},
            {"projectID": 32274, "fileID": 55, "required": true}
        ])
    );
    assert_eq!(text_in(&path, "overrides/mods/fresh.jar"), JAR);
    let after = stored_in(&path);
    assert!(!after.contains_key("overrides/mods/local.jar"));
    for name in ["modlist.html", "overrides/config/a.toml"] {
        assert_eq!(after[name], before[name], "{name}");
    }
    assert!(names(&opened(&path)).contains(&"overrides/mods/fresh.jar".to_owned()));
}

#[tokio::test]
async fn a_download_that_fails_changes_nothing() {
    let server = FakeServer::start([]);
    let scratch = Scratch::new().await;
    let path = scratch.path("pack.zip");
    curseforge(&path);
    let bytes = fs::read(&path).unwrap();
    let mut open = opened(&path);
    apply(
        &mut open,
        &Edit::Add {
            place: InsertionPoint::End,
            addon: Box::new(downloaded(
                "fresh",
                &format!("{}/fresh.jar", server.url),
                ProviderListing::Url,
            )),
        },
    );

    assert!(scratch.save(&open).await.is_err());
    assert_eq!(fs::read(&path).unwrap(), bytes);
}

fn packweave_files() -> Vec<(&'static str, String)> {
    let content = json!({
        "name": "Sodium",
        "side": "auto",
        "explicit": true,
        "disabled": false,
        "pinned": false,
        "preferred": "modrinth",
        "sources": {"modrinth": {
            "id": "AANobbMI",
            "slug": "sodium",
            "versionId": "OldVers1",
            "versionNumber": "1",
            "filename": "sodium.jar",
            "downloadUrl": "https://cdn.modrinth.com/data/AANobbMI/versions/OldVers1/sodium.jar",
            "sha1": OLD_SHA1,
            "sha512": sha512("old"),
            "fileSize": 10
        }},
        "dependents": [],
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
        "overrideSides": {"config/client.toml": "client"},
        "formatVersion": 1,
        "x-unknown": 4
    });
    let index = json!({"files": [
        {"path": "content/mods/sodium.json", "sha1": ChecksumAlgorithm::Sha1.digest(content.as_bytes())},
        {"path": "overrides/config/client.toml", "sha1": OLD_SHA1, "side": "client"}
    ]});

    vec![
        (
            "modpack.json",
            serde_json::to_string_pretty(&manifest).unwrap(),
        ),
        ("index.json", serde_json::to_string_pretty(&index).unwrap()),
        ("content/mods/sodium.json", content),
        ("overrides/config/client.toml", "x = 1\n".into()),
    ]
}

fn edit_the_packweave_pack(open: &mut OpenPack) {
    apply(
        open,
        &Edit::SetVersion {
            id: id("content/mods/sodium.json"),
            release: release("2"),
        },
    );
    apply(
        open,
        &Edit::Add {
            place: InsertionPoint::End,
            addon: Box::new(downloaded(
                "fresh",
                "https://example.com/fresh.jar",
                ProviderListing::Url,
            )),
        },
    );
    apply(
        open,
        &Edit::SetSide {
            id: id("overrides/config/client.toml"),
            side: Some(Side::Server),
        },
    );
}

fn assert_the_packweave_pack_was_edited(folder: &Path) {
    let read = |path: &str| fs::read_to_string(folder.join(path)).unwrap();
    let parsed = |path: &str| serde_json::from_str::<Value>(&read(path)).unwrap();
    let sodium = parsed("content/mods/sodium.json");
    assert_eq!(sodium["x-note"], "keep me");
    assert_eq!(sodium["sources"]["modrinth"]["versionId"], "NewVers1");
    assert_eq!(sodium["sources"]["modrinth"]["versionNumber"], "2");
    assert_eq!(sodium["sources"]["modrinth"]["sha1"], NEW_SHA1);
    assert_eq!(parsed("modpack.json")["x-unknown"], 4);
    assert_eq!(
        parsed("modpack.json")["overrideSides"]["config/client.toml"],
        "server"
    );
    let index = parsed("index.json");
    let listed: Vec<&str> = index["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| file["path"].as_str().unwrap())
        .collect();
    assert_eq!(
        listed,
        [
            "content/mods/fresh.json",
            "content/mods/sodium.json",
            "overrides/config/client.toml"
        ]
    );
    for file in &index["files"].as_array().unwrap()[..2] {
        let text = read(file["path"].as_str().unwrap());
        assert_eq!(
            file["sha1"],
            ChecksumAlgorithm::Sha1.digest(text.as_bytes())
        );
    }
    assert_eq!(index["files"][2]["side"], "server");
}

#[tokio::test]
async fn a_packweave_folder_is_edited_with_its_index() {
    let scratch = Scratch::new().await;
    let folder = scratch.path("weave");
    for (path, text) in packweave_files() {
        write(&folder, path, &text);
    }
    assert_eq!(
        pack_at(&folder),
        Some(PackFile::Unpacked(
            ModpackKind::Packweave,
            folder.join("modpack.json")
        ))
    );
    let mut open = opened(&folder);
    let client = entry(&open, "overrides/config/client.toml");
    assert_eq!(client.side.own, Some(Side::Client));

    edit_the_packweave_pack(&mut open);
    scratch.save(&open).await.unwrap();

    assert_the_packweave_pack_was_edited(&folder);

    let mut open = opened(&folder);
    apply(
        &mut open,
        &Edit::Remove {
            id: id("content/mods/sodium.json"),
        },
    );
    apply(
        &mut open,
        &Edit::Remove {
            id: id("overrides/config/client.toml"),
        },
    );
    scratch.save(&open).await.unwrap();

    let read = |path: &str| fs::read_to_string(folder.join(path)).unwrap();
    assert!(!folder.join("content/mods/sodium.json").exists());
    assert!(!read("index.json").contains("sodium"));
    assert!(!read("modpack.json").contains("client.toml"));
}

#[tokio::test]
async fn a_zipped_packweave_pack_opens_and_saves() {
    let scratch = Scratch::new().await;
    let path = scratch.path("weave.zip");
    zip_of(&path, &packweave_files());
    assert_eq!(
        pack_at(&path),
        Some(PackFile::Archive(ModpackKind::Packweave, path.clone()))
    );
    let before = stored_in(&path);
    let mut open = opened(&path);

    apply(
        &mut open,
        &Edit::SetSide {
            id: id("content/mods/sodium.json"),
            side: Some(Side::Server),
        },
    );
    scratch.save(&open).await.unwrap();

    assert_eq!(json_in(&path, "content/mods/sodium.json")["side"], "server");
    let after = stored_in(&path);
    for name in ["modpack.json", "overrides/config/client.toml"] {
        assert_eq!(after[name], before[name], "{name}");
    }
}

#[tokio::test]
async fn a_folder_with_several_packs_opens_one_in_a_fixed_order() {
    let scratch = Scratch::new().await;
    let folder = scratch.path("several");
    write(&folder, "modrinth.index.json", &mrpack_index());
    write(&folder, "manifest.json", &curseforge_manifest());

    let mrpack = folder.join("modrinth.index.json");
    assert_eq!(
        pack_at(&folder),
        Some(PackFile::Unpacked(ModpackKind::Mrpack, mrpack))
    );
    write(&folder, "mcman.kdl", "");
    assert_eq!(
        pack_at(&folder),
        Some(PackFile::Manifest(folder.join("mcman.kdl")))
    );
}

#[test]
fn what_holds_no_pack_is_none() {
    let root = TempDir::new().unwrap();
    let web = root.path().join("web");
    write(&web, "manifest.json", "{\"name\": \"an app\"}");
    zip_of(&root.path().join("files.zip"), &[("a.txt", "a".into())]);
    write(root.path(), "text.mrpack", "not a zip");

    for path in [
        web.clone(),
        web.join("manifest.json"),
        root.path().join("files.zip"),
        root.path().join("text.mrpack"),
        root.path().join("missing"),
    ] {
        assert_eq!(pack_at(&path), None, "{}", path.display());
    }
}

#[tokio::test]
async fn a_data_pack_is_added_to_a_packweave_pack_with_its_own_folder_for_them() {
    let scratch = Scratch::new().await;
    let folder = scratch.path("weave");
    for (path, text) in packweave_files() {
        let text = match path {
            "modpack.json" => text.replacen('{', "{\"datapacks\": \"config/paxi/datapacks\",", 1),
            _ => text,
        };
        write(&folder, path, &text);
    }
    let mut open = opened(&folder);
    let mut datapack = downloaded(
        "terralith",
        "https://example.invalid/terralith.zip",
        ProviderListing::Url,
    );
    datapack.folder = "datapacks";

    let edit = Edit::Add {
        place: InsertionPoint::End,
        addon: Box::new(datapack),
    };
    apply(&mut open, &edit);

    let entries = open.document.entries();
    let added = mcman_edit::Entry::find(&entries, &id("content/datapacks/terralith.json"))
        .expect("the data pack is in the pack");
    assert_eq!(added.folder, "config/paxi/datapacks");
}
