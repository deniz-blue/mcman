use std::{
    collections::HashMap,
    fs,
    io::{Cursor, Write},
    path::Path,
    process::{Child, Command},
};

use mcman_edit::{Edit, Entry, EntryId, EntryKind, InsertionPoint, NewAddon, ReleaseFile};
use mcman_editing::{
    lookup::identify_files,
    open::{open_pack, OpenPack},
    save::{plan_save, write_pack},
};
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{download::DownloadAddon, modrinth::ModrinthAddon, AddonSource},
    package::source::{download::Download, modrinth::ModrinthOrigin},
};
use mcman_ops::convert::pack_file::{pack_at, PackFile};
use mcman_resolve::{context::AppContext, package_cache::download::record_stored_object};
use mcman_test_support::{fake_server::FakeServer, scratch_project::ScratchProject};
use mcman_types::Side;
use zip::{write::FileOptions, DateTime, ZipWriter};

const NEW_JAR: &str = "PK\u{3}\u{4}a newer jar";
const ADDED_JAR: &str = "PK\u{3}\u{4}an added jar";

fn sha512(of: &str) -> String {
    ChecksumAlgorithm::Sha512.digest(of.as_bytes())
}

fn jar(path: &Path, id: &str, name: &str) {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let metadata =
        format!("{{\"schemaVersion\":1,\"id\":\"{id}\",\"name\":\"{name}\",\"version\":\"1.0\"}}");
    zip.start_file(
        "fabric.mod.json",
        FileOptions::default().last_modified_time(DateTime::default()),
    )
    .expect("a file in the jar");
    zip.write_all(metadata.as_bytes()).expect("the metadata");
    let bytes = zip.finish().expect("a jar").into_inner();
    fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
    fs::write(path, bytes).expect("the jar");
}

fn index_entry(name: &str) -> String {
    format!(
        "filename = '{name}.jar'\nname = '{name}'\nside = ''\nx-prismlauncher-version-number = '1.0'\n\n\
         [download]\nhash = 'ab'\nhash-format = 'sha512'\nmode = 'url'\n\
         url = 'https://example.com/{name}.jar'\n\n\
         [update.modrinth]\nmod-id = 'AANobbMI'\nversion = 'OldVers1'\n"
    )
}

fn instance(project: &ScratchProject, settings: &str) {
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
        &index_entry("indexed"),
    );
    project.write("instance/minecraft/config/kept.toml", "a = 1\n");
    project.write("instance/minecraft/saves/world/level.dat", "level");
}

fn opened(project: &ScratchProject) -> OpenPack {
    let file = pack_at(&project.path("instance")).expect("an instance");
    assert!(matches!(file, PackFile::Instance(_)));

    open_pack(file).expect("opens")
}

async fn save(context: &AppContext, open: &OpenPack) -> miette::Result<()> {
    let plan = plan_save(context, &open.file, open.document.as_ref()).await?;

    write_pack(&open.file, &plan.changes).await
}

fn entry(open: &OpenPack, file: &str) -> Entry {
    let id = EntryId(format!("minecraft/mods/{file}"));

    Entry::find(&open.document.entries(), &id).unwrap_or_else(|| panic!("{file} is listed"))
}

fn added(url: String) -> NewAddon {
    NewAddon {
        title: "Fresh".to_owned(),
        source: AddonSource::Download(DownloadAddon {
            url: url.clone(),
            path: RelativePath::parse("fresh.jar").expect("a path"),
            checksums: None,
            size: None,
        }),
        side: Some(Side::Both),
        folder: "mods",
        version: None,
        download: Some(Download {
            url,
            path: RelativePath::parse("fresh.jar").expect("a path"),
            checksums: Checksums::new(ChecksumAlgorithm::Sha512, sha512(ADDED_JAR))
                .expect("a checksum"),
            size: Some(ADDED_JAR.len() as u64),
            modrinth: Some(ModrinthOrigin {
                project_id: "P7dR8mSH".to_owned(),
                project_slug: Some("fresh".to_owned()),
                project_title: "Fresh".to_owned(),
                version_id: "FreshVr1".to_owned(),
            }),
            curseforge: None,
        }),
    }
}

fn newer(url: String) -> ReleaseFile {
    ReleaseFile {
        version_id: "NewVers1".to_owned(),
        version_number: "2.0".to_owned(),
        file_name: "indexed-2.jar".to_owned(),
        url,
        sha512: sha512(NEW_JAR),
        sha1: "1111111111111111111111111111111111111111".to_owned(),
        size: Some(NEW_JAR.len() as u64),
    }
}

#[tokio::test]
async fn an_instance_shows_what_each_jar_is() {
    let project = ScratchProject::new("");
    instance(&project, "");

    let open = opened(&project);

    let header = open.document.header();
    assert_eq!(header.name, "Mine");
    assert_eq!(header.minecraft.as_deref(), Some("1.21.1"));
    assert_eq!(header.loaders, ["fabric"]);
    let indexed = entry(&open, "indexed.jar");
    assert_eq!(indexed.kind, EntryKind::Addon);
    assert_eq!(indexed.modrinth.expect("known").project, "AANobbMI");
    assert_eq!(entry(&open, "unknown.jar").name, "Unknown Mod");
    assert_eq!(entry(&open, "unknown.jar").kind, EntryKind::File);
    assert!(entry(&open, "off.jar.disabled").is_disabled);
    assert_eq!(open.document.hashes_to_identify().len(), 2);
    assert_eq!(open.document.warning_before_editing(), None);
    assert!(!open.document.can_be_saved_as());
}

fn assert_the_index_names_the_new_version(project: &ScratchProject) {
    let index = project.read("instance/minecraft/mods/.index/indexed.pw.toml");
    for line in [
        "indexed-2.jar",
        "NewVers1",
        "x-prismlauncher-version-number = '2.0'",
    ] {
        assert!(
            index.replace('"', "'").contains(line),
            "no {line} in:\n{index}"
        );
    }
}

#[tokio::test]
async fn saving_an_instance_changes_only_what_the_edit_is_about() {
    let project = ScratchProject::new("");
    instance(&project, "");
    let server = FakeServer::start([("/new.jar", NEW_JAR), ("/fresh.jar", ADDED_JAR)]);
    let context = project.context().await;
    let mut open = opened(&project);
    let unknown = fs::read(project.path("instance/minecraft/mods/unknown.jar")).expect("reads");

    for edit in [
        Edit::SetVersion {
            id: entry(&open, "indexed.jar").id,
            release: newer(format!("{}/new.jar", server.url)),
        },
        Edit::Add {
            place: InsertionPoint::End,
            addon: Box::new(added(format!("{}/fresh.jar", server.url))),
        },
        Edit::Remove {
            id: entry(&open, "off.jar.disabled").id,
        },
    ] {
        open.document.apply(&edit).expect("applies");
    }
    save(&context, &open).await.expect("saves");

    let mods = project.path("instance/minecraft/mods");
    assert!(!mods.join("indexed.jar").exists());
    assert!(!mods.join("off.jar.disabled").exists());
    assert_eq!(
        project.read("instance/minecraft/mods/indexed-2.jar"),
        NEW_JAR
    );
    assert_eq!(project.read("instance/minecraft/mods/fresh.jar"), ADDED_JAR);
    assert_the_index_names_the_new_version(&project);
    assert!(project
        .read("instance/minecraft/mods/.index/fresh-jar.pw.toml")
        .contains("P7dR8mSH"));
    assert_eq!(fs::read(mods.join("unknown.jar")).expect("reads"), unknown);
    assert_eq!(
        project.read("instance/minecraft/config/kept.toml"),
        "a = 1\n"
    );
    assert_eq!(
        project.read("instance/minecraft/saves/world/level.dat"),
        "level"
    );

    let again = opened(&project);
    assert_eq!(
        entry(&again, "fresh.jar")
            .modrinth
            .expect("known")
            .version_id,
        Some("FreshVr1".to_owned())
    );
}

#[tokio::test]
async fn a_jar_without_an_index_entry_gets_one_named_after_the_mod() {
    let project = ScratchProject::new("");
    instance(&project, "");
    let server = FakeServer::start([("/new.jar", NEW_JAR)]);
    let context = project.context().await;
    let mut open = opened(&project);
    let held = ModrinthAddon::new("AANobbMI", Some("OldVers1".to_owned()));
    let found: HashMap<String, ModrinthAddon> = open
        .document
        .hashes_to_identify()
        .into_iter()
        .map(|hash| (hash, held.clone()))
        .collect();
    open.document.identify_files(&found);

    open.document
        .apply(&Edit::SetVersion {
            id: entry(&open, "unknown.jar").id,
            release: newer(format!("{}/new.jar", server.url)),
        })
        .expect("applies");
    save(&context, &open).await.expect("saves");

    let index = project.read("instance/minecraft/mods/.index/unknown-mod.pw.toml");
    assert!(index.contains("name = \"Unknown Mod\""), "{index}");
}

#[tokio::test]
async fn the_store_answers_for_a_jar_it_downloaded_from_modrinth() {
    let project = ScratchProject::new("");
    let mut context = project.context().await;
    context.api_urls.modrinth = "http://127.0.0.1:1".to_owned();
    let hash = sha512(ADDED_JAR);
    let download = Download {
        url: "https://example.com/fresh.jar".to_owned(),
        path: RelativePath::parse("fresh.jar").expect("a path"),
        checksums: Checksums::new(ChecksumAlgorithm::Sha512, hash.clone()).expect("a checksum"),
        size: None,
        modrinth: Some(ModrinthOrigin {
            project_id: "P7dR8mSH".to_owned(),
            project_slug: None,
            project_title: "Fresh".to_owned(),
            version_id: "FreshVr1".to_owned(),
        }),
        curseforge: None,
    };
    let object = context
        .store
        .objects()
        .put_bytes(ADDED_JAR.as_bytes())
        .await
        .expect("stores");
    record_stored_object(&context.store, &download, &object)
        .await
        .expect("records");

    let found = identify_files(&context, std::slice::from_ref(&hash))
        .await
        .expect("identifies");

    assert_eq!(found[&hash].id, "P7dR8mSH");
    assert_eq!(found[&hash].version.as_deref(), Some("FreshVr1"));
}

#[tokio::test]
async fn a_failed_download_changes_nothing() {
    let project = ScratchProject::new("");
    instance(&project, "");
    let server = FakeServer::start([("/fresh.jar", ADDED_JAR)]);
    let context = project.context().await;
    let mut open = opened(&project);

    for edit in [
        Edit::Remove {
            id: entry(&open, "unknown.jar").id,
        },
        Edit::Add {
            place: InsertionPoint::End,
            addon: Box::new(added(format!("{}/missing.jar", server.url))),
        },
    ] {
        open.document.apply(&edit).expect("applies");
    }

    assert!(save(&context, &open).await.is_err());
    assert!(project
        .path("instance/minecraft/mods/unknown.jar")
        .is_file());
    assert!(!project.path("instance/minecraft/mods/fresh.jar").exists());
}

#[test]
fn an_instance_that_updates_from_a_pack_asks_first() {
    for settings in [
        "ManagedPack=true\n",
        "PreLaunchCommand=$INST_JAVA -jar packwiz-installer-bootstrap.jar https://x/pack.toml\n",
        "JvmArgs=-javaagent:unsup.jar\n",
    ] {
        let project = ScratchProject::new("");
        instance(&project, settings);

        assert!(
            opened(&project).document.warning_before_editing().is_some(),
            "{settings}"
        );
    }
}

struct Game(Child);

impl Drop for Game {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[cfg(unix)]
#[tokio::test]
async fn nothing_is_saved_while_the_game_runs() {
    let project = ScratchProject::new("");
    instance(&project, "");
    let java = project.path("java");
    std::os::unix::fs::symlink("/bin/sh", &java).expect("a stand-in for java");
    let natives = format!(
        "-Djava.library.path={}",
        project.path("instance/natives").display()
    );
    let _game = Game(
        Command::new(&java)
            .args(["-c", "sleep 30; true", &natives])
            .spawn()
            .expect("starts"),
    );
    let context = project.context().await;
    let mut open = opened(&project);
    open.document
        .apply(&Edit::Remove {
            id: entry(&open, "unknown.jar").id,
        })
        .expect("applies");

    let refused = save(&context, &open).await.expect_err("refused");

    assert!(refused.to_string().contains("running"), "{refused}");
    assert!(project
        .path("instance/minecraft/mods/unknown.jar")
        .is_file());
}
