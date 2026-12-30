mod common;

use std::{
    collections::HashMap,
    fs,
    io::{Cursor, Write},
    path::Path,
};

use common::*;
use mcman_edit::Entry;
use mcman_editing::{
    describe::{DescriptionKey, Descriptions},
    disk::{count_files, list_folder, preview_file},
    lookup::{EntryKey, ProjectInfo, Projects},
    open::open_pack,
};
use mcman_io::checksum::ChecksumAlgorithm;
use mcman_model::addons::{modrinth::ModrinthAddon, AddonSource};
use mcman_ops::convert::pack_file::pack_at;
use mcman_tui::{App, DiskRead, IconSet, Reply, WorkerRequest};
use ratatui::{buffer::Buffer, crossterm::event::KeyCode};
use serde_json::{json, Value};
use tempfile::TempDir;
use zip::{write::FileOptions, DateTime, ZipWriter};

const SIZE: (u16, u16) = (200, 120);
const HELD_BY_MODRINTH: &str = "a jar Modrinth knows";

fn sha512(of: &str) -> String {
    ChecksumAlgorithm::Sha512.digest(of.as_bytes())
}

fn write(root: &Path, path: &str, contents: impl AsRef<[u8]>) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, contents).unwrap();
}

fn projects_of(entries: &[Entry]) -> Projects {
    Entry::walk(entries)
        .filter_map(|entry| {
            let info = ProjectInfo {
                slug: entry.name.clone(),
                project_id: entry.name.clone(),
                version_number: Some("1.0.0".into()),
                latest_matching: None,
                why_no_version_matches: None,
                newer: Some(newer("2.0.0")),
                requires: Vec::new(),
            };

            Some((EntryKey::of(entry)?, info))
        })
        .collect()
}

#[derive(Clone, Copy)]
enum Described {
    ByTitle,
    NotFound,
}

fn descriptions_of(addons: &[AddonSource], described: Described) -> Descriptions {
    addons
        .iter()
        .map(|addon| {
            let title = match described {
                Described::ByTitle => Some(titled(&format!("Title of {}", addon.name()))),
                Described::NotFound => None,
            };

            (DescriptionKey::of(addon), title)
        })
        .collect()
}

fn answer(app: &mut App, request: WorkerRequest, described: Described) {
    let reply = match request {
        WorkerRequest::LookUp { entries, .. } => Reply::LookedUp(Ok(projects_of(&entries))),
        WorkerRequest::IdentifyFiles(hashes) => {
            let held = sha512(HELD_BY_MODRINTH);
            let found = hashes
                .into_iter()
                .filter(|hash| *hash == held)
                .map(|hash| {
                    let addon = ModrinthAddon::new("AANobbMI", Some("OldVers1".into()));

                    (hash, addon)
                })
                .collect::<HashMap<_, _>>();

            Reply::FilesIdentified(Ok(found))
        }
        WorkerRequest::DescribeRows(addons) => {
            Reply::Described(descriptions_of(&addons, described))
        }
        WorkerRequest::DescribeOpened(addon) => {
            let addons = std::slice::from_ref(&*addon);

            Reply::Described(descriptions_of(addons, described))
        }
        WorkerRequest::Disk(DiskRead::List(folder)) => {
            let listed = list_folder(&folder).map_err(|error| error.to_string());
            Reply::Listed(folder, listed)
        }
        WorkerRequest::Disk(DiskRead::Count(folder)) => {
            let counted = count_files(&folder).map_err(|error| error.to_string());
            Reply::Counted(folder, counted)
        }
        WorkerRequest::Disk(DiskRead::Preview(path)) => {
            let preview = preview_file(&path).map_err(|error| error.to_string());
            Reply::Previewed(path, preview)
        }
        _ => return,
    };
    app.on_reply(reply);
}

fn settled(app: &mut App, described: Described) -> Buffer {
    for _ in 0..5 {
        render(app, SIZE);
        let requests = app.take_commands(later());
        if requests.is_empty() {
            break;
        }
        for request in requests {
            answer(app, request, described);
        }
    }

    drawn(app, SIZE)
}

fn without_blank_lines(screen: &str) -> String {
    screen
        .lines()
        .map(|line| line.trim_end_matches([' ', '|']))
        .filter(|line| !line.is_empty())
        .map(|line| format!("{line}\n"))
        .collect()
}

fn every_row(mut app: App, described: Described) -> String {
    settled(&mut app, described);
    press(&mut app, &[KeyCode::Char('='), KeyCode::Home]);
    let mut before = settled(&mut app, described);
    let mut shown = without_blank_lines(&render(&mut app, SIZE));

    for _ in 0..200 {
        press(&mut app, &[KeyCode::Down]);
        let screen = settled(&mut app, described);
        if screen == before {
            break;
        }
        shown.push_str("=== next row\n");
        shown.push_str(&without_blank_lines(&render(&mut app, SIZE)));
        before = screen;
    }

    shown
}

fn assert_looks(name: &str, root: &Path) {
    let shown: String = [Described::NotFound, Described::ByTitle]
        .into_iter()
        .map(|described| match pack_at(root).map(open_pack) {
            Some(Ok(pack)) => {
                let app = with_icons(App::new(pack), IconSet::Plain);

                every_row(app, described)
            }
            Some(Err(error)) => format!("does not open: {error}\n"),
            None => "not a pack\n".to_owned(),
        })
        .collect();
    let folder = root.file_name().unwrap().to_string_lossy();
    let shown = shown
        .replace(&root.display().to_string(), "<root>")
        .replace(folder.as_ref(), "<folder>");
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/looks/{name}.txt"));

    if std::env::var_os("UPDATE_LOOKS").is_some() {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, shown).unwrap();
    } else {
        let expected = fs::read_to_string(&path).unwrap();
        assert!(
            shown == expected,
            "`{name}` looks different, UPDATE_LOOKS=1 writes it again\n{shown}"
        );
    }
}

fn pack(files: &[(&str, &str)]) -> TempDir {
    let root = tempfile::Builder::new().prefix("pack").tempdir().unwrap();
    for (path, contents) in files {
        write(root.path(), path, contents);
    }

    root
}

const MANIFEST_OF_EVERY_LINE: &str = r#"platform minecraft version="1.21.1"
platform fabric loader="0.16.10"
meta name="looks" version="1.0"

dir mods {
	use modrinth sodium
	use modrinth lithium version="mc1.21.1-0.14.7" meta:side=server
	use modrinth iris version="AbCd1234" loader=fabric meta:overwrite=#false
	use curseforge jei
	use curseforge 238222 version="100"
	use hangar ViaVersion version="5.0.0"
	use spigot 34315
	use github owner/repo tag="v1"
	use download "https://example.com/files/thing.jar"
	use file "./local.jar" path="renamed.jar"
	use folder "./extras"
	dir "." meta:side=client {
		use modrinth modmenu channel=beta
	}
	package tools {
		use download "https://example.com/tool.zip"
		build {
			execute "make"
		}
		select "out/a.jar" "a.jar"
	}
}
include mrpack "https://example.com/pack.mrpack" {
	exclude modrinth sodium
}
group server meta:side=server {
	platform paper
	target server path="./server" type=server
	dir plugins {
		use modrinth luckperms
		use modrinth spark channel=beta
	}
}
target client type=client
target pack type=packwiz side=client
"#;

const LOCK_OF_SODIUM: &str = r#"lock version=1
target client type=client {
    platform fabric loader="0.16.10"
    platform minecraft version="1.21.1"
}
use modrinth sodium version="0.6.0" lock:dir=mods lock:targets=client {
    download "https://cdn.modrinth.com/data/AANobbMI/versions/OldVers1/sodium-0.6.0.jar" sha1="1111111111111111111111111111111111111111" modrinth:project=AANobbMI modrinth:slug=sodium modrinth:title=Sodium modrinth:version=OldVers1
}
"#;

#[test]
fn a_manifest() {
    let root = pack(&[
        ("mcman.kdl", MANIFEST_OF_EVERY_LINE),
        ("mcman.lock", LOCK_OF_SODIUM),
        ("local.jar", "a jar"),
        ("extras/one.txt", "one"),
        ("extras/deeper/two.txt", "two"),
        ("mods/not-in-pack.jar", "stray"),
    ]);

    assert_looks("manifest", root.path());
}

#[test]
fn a_broken_manifest() {
    let broken = "platform minecraft version=\"1.21.1\"\nmeta name=\"broken\"\ndir mods meta:side=sideways {\n\tuse modrinth\n\tuse modrinth sodium channel=nightly\n\tuse modrinth iris unknown=2\n\tuse file\n\tuse nowhere thing\n\tfrobnicate something\n\tpackage {\n\t}\n}\ninclude nothing\ngroup {\n}\ntarget\n";
    let root = pack(&[("mcman.kdl", broken)]);

    assert_looks("manifest_broken", root.path());
}

fn mrpack_index() -> String {
    let file = |path: &str, held: &str, env: Option<Value>| {
        let mut file = json!({
            "path": path,
            "hashes": {"sha1": "1".repeat(40), "sha512": sha512(held)},
            "downloads": [format!("https://example.com/{path}")],
            "fileSize": 10,
        });
        if let Some(env) = env {
            file["env"] = env;
        }

        file
    };
    let index = json!({
        "formatVersion": 1,
        "game": "minecraft",
        "versionId": "1.0",
        "name": "Looks",
        "summary": "a pack",
        "files": [
            file("mods/sodium.jar", HELD_BY_MODRINTH, Some(json!({"client": "required", "server": "unsupported"}))),
            file("mods/other.jar", "other", None),
            file("mods/optional.jar", "optional", Some(json!({"client": "optional", "server": "required"}))),
            file("resourcepacks/pretty.zip", "pretty", None),
        ],
        "dependencies": {"minecraft": "1.21.1", "fabric-loader": "0.16.10"}
    });

    index.to_string()
}

#[test]
fn an_mrpack() {
    let index = mrpack_index();
    let root = pack(&[
        ("modrinth.index.json", &index),
        ("overrides/config/a.toml", "a = 1\n"),
        ("client-overrides/config/b.toml", "b = 1\n"),
        ("server-overrides/server.properties", "motd=hi\n"),
        ("overrides/mods/local.jar", "local"),
        ("icon.png", "not really"),
    ]);

    assert_looks("mrpack", root.path());
}

#[test]
fn a_broken_mrpack() {
    let root = pack(&[(
        "modrinth.index.json",
        "{\"formatVersion\": 1, \"files\": 4}",
    )]);

    assert_looks("mrpack_broken", root.path());
}

#[test]
fn a_curseforge_pack() {
    let manifest = json!({
        "minecraft": {"version": "1.20.1", "modLoaders": [{"id": "forge-47.2.0", "primary": true}]},
        "manifestType": "minecraftModpack",
        "manifestVersion": 1,
        "name": "Curse",
        "version": "3",
        "author": "someone",
        "files": [
            {"projectID": 238_222, "fileID": 100, "required": true},
            {"projectID": 306_612, "fileID": 7, "required": false}
        ],
        "overrides": "overrides"
    })
    .to_string();
    let root = pack(&[
        ("manifest.json", &manifest),
        ("modlist.html", "<ul></ul>"),
        ("overrides/config/a.toml", "a = 1\n"),
        ("overrides/mods/local.jar", "local"),
    ]);

    assert_looks("curseforge", root.path());
}

#[test]
fn a_broken_curseforge_pack() {
    let root = pack(&[(
        "manifest.json",
        "{\"manifestType\": \"minecraftModpack\", \"manifestVersion\": 1}",
    )]);

    assert_looks("curseforge_broken", root.path());
}

fn packweave_content(name: &str, provider: &str, id: &str, extra: &Value) -> String {
    let mut source = json!({
        "id": id,
        "slug": name,
        "versionId": "OldVers1",
        "versionNumber": "1.4",
        "filename": format!("{name}.jar"),
        "downloadUrl": format!("https://example.com/{name}.jar"),
        "sha1": "1".repeat(40),
        "sha512": sha512(name),
        "fileSize": 10
    });
    if provider == "url" {
        source["url"] = json!(format!("https://example.com/{name}.jar"));
    }
    let mut content = json!({
        "name": name,
        "side": "auto",
        "explicit": true,
        "disabled": false,
        "preferred": provider,
        "sources": {provider: source},
        "dependents": [],
        "clientSide": "required",
        "serverSide": "required"
    });
    for (key, value) in extra.as_object().unwrap() {
        content[key.as_str()] = value.clone();
    }

    content.to_string()
}

#[test]
fn a_packweave_pack() {
    let manifest = json!({
        "name": "Weave",
        "version": "1.0.0",
        "minecraft": "1.21.1",
        "loader": "fabric",
        "loaderVersion": "0.16.10",
        "overrideSides": {"config/client.toml": "client"},
        "formatVersion": 1
    })
    .to_string();
    let index = json!({"files": []}).to_string();
    let sodium = packweave_content("sodium", "modrinth", "AANobbMI", &json!({}));
    let pinned = packweave_content(
        "pinned",
        "modrinth",
        "PINNED01",
        &json!({"pinned": true, "disabled": true, "serverSide": "unsupported"}),
    );
    let curse = packweave_content("jei", "curseforge", "238222", &json!({}));
    let by_url = packweave_content("plain", "url", "", &json!({"name": ""}));
    let root = pack(&[
        ("modpack.json", &manifest),
        ("index.json", &index),
        ("content/mods/sodium.json", &sodium),
        ("content/mods/pinned.json", &pinned),
        ("content/mods/jei.json", &curse),
        ("content/mods/plain.json", &by_url),
        ("overrides/config/client.toml", "x = 1\n"),
        ("overrides/config/both.toml", "y = 1\n"),
        ("readme.md", "words"),
    ]);

    assert_looks("packweave", root.path());
}

#[test]
fn a_broken_packweave_pack() {
    let manifest =
        json!({"name": "Weave", "version": "1.0.0", "minecraft": "1.21.1", "formatVersion": 1})
            .to_string();
    let root = pack(&[
        ("modpack.json", &manifest),
        ("index.json", "{\"files\": []}"),
        ("content/mods/broken.json", "{\"name\": 4"),
    ]);

    assert_looks("packweave_broken", root.path());
}

const PACK_TOML: &str = "name = \"Looks\"\nauthor = \"someone\"\nversion = \"2\"\npack-format = \"packwiz:1.1.0\"\n[index]\nfile = \"index.toml\"\nhash-format = \"sha256\"\nhash = \"0\"\n[versions]\nminecraft = \"1.21.1\"\nfabric = \"0.16.10\"\n";

#[test]
fn a_packwiz_pack() {
    let create = "name = \"Create\"\nfilename = \"create.jar\"\nside = \"both\"\npin = true\n[download]\nurl = \"https://example.com/create.jar\"\nhash-format = \"sha512\"\nhash = \"cc\"\n[update.modrinth]\nmod-id = \"LNytGWDc\"\nversion = \"OldVers1\"\n";
    let sodium = "name = \"Sodium\"\nfilename = \"sodium.jar\"\nside = \"client\"\n[download]\nurl = \"https://example.com/sodium.jar\"\nhash-format = \"sha1\"\nhash = \"1111111111111111111111111111111111111111\"\n[update.modrinth]\nmod-id = \"AANobbMI\"\nversion = \"NewVers1\"\n";
    let jei = "name = \"Just Enough Items\"\nfilename = \"jei.jar\"\nside = \"\"\n[download]\nhash-format = \"sha1\"\nhash = \"2222222222222222222222222222222222222222\"\nmode = \"metadata:curseforge\"\n[update.curseforge]\nfile-id = 100\nproject-id = 238222\n";
    let plain = "name = \"Plain\"\nfilename = \"plain.jar\"\nside = \"server\"\n[download]\nurl = \"https://example.com/plain.jar\"\nhash-format = \"sha256\"\nhash = \"ab\"\n";
    let root = pack(&[
        ("pack.toml", PACK_TOML),
        ("index.toml", "hash-format = \"sha256\"\n"),
        ("mods/create.pw.toml", create),
        ("mods/sodium.pw.toml", sodium),
        ("mods/jei.pw.toml", jei),
        ("mods/plain.pw.toml", plain),
        ("config/a.toml", "a = 1\n"),
        ("options.txt", "fov:90\n"),
    ]);

    assert_looks("packwiz", root.path());
}

#[test]
fn a_packwiz_pack_with_broken_metafiles() {
    let half = "name = \"Half\"\nfilename = \"half.jar\"\nside = \"client\"\n[update.modrinth]\nmod-id = \"AANobbMI\"\n";
    let root = pack(&[
        ("pack.toml", PACK_TOML),
        ("index.toml", "hash-format = \"sha256\"\n"),
        ("mods/half.pw.toml", half),
        ("mods/garbage.pw.toml", "name = [\n"),
        ("mods/empty.pw.toml", ""),
    ]);

    assert_looks("packwiz_broken", root.path());
}

fn jar(root: &Path, path: &str, name: &str) {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let metadata =
        format!("{{\"schemaVersion\":1,\"id\":\"mod\",\"name\":\"{name}\",\"version\":\"1.0\"}}");
    zip.start_file(
        "fabric.mod.json",
        FileOptions::default().last_modified_time(DateTime::default()),
    )
    .unwrap();
    zip.write_all(metadata.as_bytes()).unwrap();
    write(root, path, zip.finish().unwrap().into_inner());
}

fn instance(files: &[(&str, &str)]) -> TempDir {
    let root = pack(files);
    write(
        root.path(),
        "instance.cfg",
        "[General]\nInstanceType=OneSix\nname=Looks\n",
    );
    write(
        root.path(),
        "mmc-pack.json",
        "{\"formatVersion\":1,\"components\":[{\"uid\":\"net.minecraft\",\"version\":\"1.21.1\"},{\"uid\":\"net.fabricmc.fabric-loader\",\"version\":\"0.16.10\"}]}",
    );

    root
}

#[test]
fn an_instance() {
    let indexed = "filename = 'indexed.jar'\nname = 'Indexed by Prism'\nside = ''\nx-prismlauncher-version-number = '1.0'\n[download]\nhash = 'ab'\nhash-format = 'sha512'\nmode = 'url'\nurl = 'https://example.com/indexed.jar'\n[update.modrinth]\nmod-id = 'AANobbMI'\nversion = 'OldVers1'\n";
    let curse = "filename = 'curse.jar'\nname = 'From CurseForge'\nside = ''\n[download]\nhash-format = 'sha1'\nhash = '2222222222222222222222222222222222222222'\nmode = 'metadata:curseforge'\n[update.curseforge]\nfile-id = 100\nproject-id = 238222\n";
    let root = instance(&[
        ("minecraft/mods/.index/indexed.pw.toml", indexed),
        ("minecraft/mods/.index/curse.pw.toml", curse),
        ("minecraft/mods/known.jar", HELD_BY_MODRINTH),
        ("minecraft/mods/plain.jar", "not a zip"),
        ("minecraft/config/kept.toml", "a = 1\n"),
        ("minecraft/saves/world/level.dat", "level"),
    ]);
    jar(root.path(), "minecraft/mods/indexed.jar", "Indexed");
    jar(root.path(), "minecraft/mods/curse.jar", "Curse");
    jar(root.path(), "minecraft/mods/unknown.jar", "Unknown Mod");
    jar(root.path(), "minecraft/mods/off.jar.disabled", "Turned Off");
    jar(root.path(), "minecraft/resourcepacks/pretty.zip", "Pretty");

    assert_looks("instance", root.path());
}

#[test]
fn an_instance_with_a_broken_index() {
    let root = instance(&[
        ("minecraft/mods/.index/indexed.pw.toml", "name = [\n"),
        ("minecraft/mods/indexed.jar", "not a zip"),
    ]);

    assert_looks("instance_broken", root.path());
}
