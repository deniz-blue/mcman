use std::{fs, os::unix::fs::PermissionsExt, path::Path, sync::Arc};

use mcman_edit::{Edit, EntryId, FileContents, FileRewrite, InsertionPoint, NewAddon};
use mcman_editing::{
    disk::{list_folder, preview_file, FilePreview},
    open::open_pack,
    save::{plan_save, write_changes, LockProblem},
};
use mcman_io::relative_path::RelativePath;
use mcman_model::addons::{file::FileAddon, modrinth::ModrinthAddon, AddonSource};
use mcman_ops::convert::pack_file::{pack_at, PackFile};
use mcman_resolve::context::AppContext;
use mcman_store::Store;
use mcman_types::Side;
use tempfile::TempDir;

const PACK: &str = "name = \"t\"\npack-format = \"packwiz:1.1.0\"\n\n[index]\nfile = \"index.toml\"\nhash-format = \"sha256\"\nhash = \"0\"\n\n[versions]\nminecraft = \"1.21.1\"\n";
const MOD: &str = "name = \"A\"\nfilename = \"a.jar\"\n\n[download]\nurl = \"u\"\nhash-format = \"sha512\"\nhash = \"h\"\n";

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn pack() -> TempDir {
    let root = TempDir::new().unwrap();
    for (path, text) in [
        ("pack.toml", PACK),
        ("index.toml", "hash-format = \"sha256\"\n"),
        ("mods/a.pw.toml", MOD),
        ("tools/script", "x"),
        (".git/HEAD", "x"),
        (".packwizignore", "tools/\n"),
    ] {
        write(root.path(), path, text);
    }

    root
}

#[tokio::test]
async fn an_edit_is_written_only_over_what_was_read() {
    let root = pack();
    let file = pack_at(root.path()).unwrap();
    assert_eq!(file, PackFile::Packwiz(root.path().join("pack.toml")));
    let mut open = open_pack(file).unwrap();
    open.document
        .apply(&Edit::Remove {
            id: EntryId("mods/a.pw.toml".into()),
        })
        .unwrap();
    let changes = open.document.changes();

    write(root.path(), "mods/a.pw.toml", "changed");
    assert!(write_changes(&changes).await.is_err());
    assert_eq!(
        fs::read_to_string(root.path().join("pack.toml")).unwrap(),
        PACK
    );

    write(root.path(), "mods/a.pw.toml", MOD);
    write_changes(&changes).await.unwrap();
    assert!(!root.path().join("mods/a.pw.toml").exists());
    let index = fs::read_to_string(root.path().join("index.toml")).unwrap();
    assert!(!index.contains("tools") && !index.contains(".git") && !index.contains("a.pw"));
}

fn change(path: &Path, before: Option<&str>, after: &str) -> FileRewrite {
    FileRewrite {
        path: path.to_owned(),
        before: before.map(FileContents::from),
        after: Some(after.into()),
    }
}

#[tokio::test]
async fn nothing_is_written_when_one_file_cannot_be() {
    let root = TempDir::new().unwrap();
    write(root.path(), "first", "old");
    let locked = root.path().join("locked");
    fs::create_dir(&locked).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
    let changes = [
        change(&root.path().join("first"), Some("old"), "new"),
        change(&locked.join("second"), None, "new"),
    ];

    assert!(write_changes(&changes).await.is_err());
    assert_eq!(
        fs::read_to_string(root.path().join("first")).unwrap(),
        "old"
    );
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 2);
}

#[tokio::test]
async fn a_linked_file_stays_linked() {
    let root = TempDir::new().unwrap();
    write(root.path(), "real", "old");
    let link = root.path().join("link");
    std::os::unix::fs::symlink("real", &link).unwrap();

    write_changes(&[change(&link, Some("old"), "new")])
        .await
        .unwrap();

    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(fs::read_to_string(root.path().join("real")).unwrap(), "new");
}

#[tokio::test]
async fn a_save_lists_files_changed_while_the_pack_was_open() {
    let root = pack();
    write(root.path(), "config/a.toml", "a = 1\n");
    let file = pack_at(root.path()).unwrap();
    let mut open = open_pack(file.clone()).unwrap();
    open.document
        .apply(&Edit::Remove {
            id: EntryId("mods/a.pw.toml".into()),
        })
        .unwrap();

    write(root.path(), "config/a.toml", "a = 2\n");
    write(
        root.path(),
        "pack.toml",
        &PACK.replace("name = \"t\"", "name = \"u\""),
    );
    let store = TempDir::new().unwrap();
    let context = AppContext::new(Arc::new(Store::open(store.path()).await.unwrap()));
    let plan = plan_save(&context, &file, open.document.as_ref())
        .await
        .unwrap();
    write_changes(&plan.changes).await.unwrap();

    let written = fs::read_to_string(root.path().join("pack.toml")).unwrap();
    assert!(written.contains("name = \"u\""), "{written}");
    let index = fs::read_to_string(root.path().join("index.toml")).unwrap();
    assert!(index.contains(&digest("a = 2\n")), "{index}");
}

fn digest(text: &str) -> String {
    mcman_io::checksum::ChecksumAlgorithm::Sha256.digest(text.as_bytes())
}

#[tokio::test]
async fn an_entry_no_target_installs_does_not_fail_the_lock() {
    let root = TempDir::new().unwrap();
    write(
        root.path(),
        "mcman.kdl",
        "platform minecraft version=\"1.21.1\"\nplatform neoforge loader=\"21.1.249\"\ndir mods {\n}\ntarget server path=\"./server\" type=server\n",
    );
    let file = pack_at(root.path()).unwrap();
    let mut open = open_pack(file.clone()).unwrap();
    let addon = NewAddon {
        name: "sodium".into(),
        title: "Sodium".into(),
        source: AddonSource::Modrinth(ModrinthAddon {
            id: "sodium".into(),
            version: None,
            channel: None,
            loader: None,
            files: Vec::new(),
        }),
        side: Some(Side::Client),
        folder: "mods",
        version: None,
        download: None,
    };
    open.document
        .apply(&Edit::Add {
            place: InsertionPoint::End,
            addon: Box::new(addon),
        })
        .unwrap();
    let store = TempDir::new().unwrap();
    let context = AppContext::new(Arc::new(Store::open(store.path()).await.unwrap()));

    let plan = plan_save(&context, &file, open.document.as_ref())
        .await
        .unwrap();

    assert_eq!(plan.lock_problem, None);
}

#[tokio::test]
async fn a_save_locks_every_entry_that_is_not_broken() {
    let root = TempDir::new().unwrap();
    write(root.path(), "there.txt", "there");
    write(
        root.path(),
        "mcman.kdl",
        "use file \"./missing.txt\"\ntarget files path=\"./out\"\n",
    );
    let file = pack_at(root.path()).unwrap();
    let mut open = open_pack(file.clone()).unwrap();
    let addon = NewAddon {
        name: "there".into(),
        title: "There".into(),
        source: AddonSource::File(FileAddon {
            from: "there.txt".into(),
            path: RelativePath::parse("there.txt").unwrap(),
            url: None,
        }),
        side: None,
        folder: "",
        version: None,
        download: None,
    };
    open.document
        .apply(&Edit::Add {
            place: InsertionPoint::End,
            addon: Box::new(addon),
        })
        .unwrap();
    let store = TempDir::new().unwrap();
    let context = AppContext::new(Arc::new(Store::open(store.path()).await.unwrap()));

    let plan = plan_save(&context, &file, open.document.as_ref())
        .await
        .unwrap();

    let Some(LockProblem::EntriesNotLocked(entries)) = plan.lock_problem else {
        panic!("one entry is broken");
    };
    let listed: Vec<(&str, &str)> = entries
        .iter()
        .map(|entry| (entry.name.as_str(), entry.reason.as_str()))
        .collect();
    assert_eq!(listed, [("missing.txt", "No such file or directory")]);
    let lockfile = plan
        .changes
        .iter()
        .find(|change| change.path.ends_with("mcman.lock"))
        .and_then(|change| change.after.as_ref()?.text())
        .expect("a lockfile change");
    assert!(lockfile.contains("there.txt"), "{lockfile}");
}

#[tokio::test]
async fn a_manifest_with_a_mistake_opens_and_can_be_mended() {
    let root = TempDir::new().unwrap();
    write(
        root.path(),
        "mcman.kdl",
        "platform minecraft version=\"1.21.1\"\nplatform neoforge loader=\"21.1.251\"\ndir mods {\n    use modrint sodium\n}\n",
    );
    let mut open = open_pack(pack_at(root.path()).unwrap()).unwrap();
    assert_eq!(open.document.problems().len(), 1);

    open.document
        .apply(&Edit::Remove {
            id: EntryId("2/0".into()),
        })
        .unwrap();
    assert!(open.document.problems().is_empty());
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

#[test]
fn a_line_shows_the_version_locked_for_its_own_targets() {
    let root = TempDir::new().unwrap();
    write(root.path(), "mcman.kdl", TWO_LOADERS);
    write(root.path(), "mcman.lock", ONE_LOCKED_FOR_EACH);
    let open = open_pack(pack_at(root.path()).unwrap()).unwrap();
    let mut entries = open.document.entries();
    open.locked.fill(&mut entries);
    let lithium_of = |group: usize| entries[group].children[1].children[0].version.as_deref();

    assert_eq!(lithium_of(1), Some("1-neoforge"));
    assert_eq!(lithium_of(2), Some("1-fabric"));
}

#[test]
fn a_jar_preview_reads_its_metadata_as_the_loader_does() {
    let folder = TempDir::new().unwrap();
    let path = folder.path().join("a.jar");
    let mut jar = zip::ZipWriter::new(fs::File::create(&path).unwrap());
    jar.start_file("plugin.yml", zip::write::FileOptions::default())
        .unwrap();
    std::io::Write::write_all(&mut jar, b"name: A\nversion: 2.1 # bumped\n").unwrap();
    jar.finish().unwrap();

    let preview = preview_file(&path).unwrap();

    let expected = [("name", "A"), ("version", "2.1"), ("for", "Bukkit plugin")]
        .map(|(name, value)| (name, value.to_owned()));
    assert_eq!(preview, FilePreview::Jar(expected.to_vec()));
}

#[test]
fn a_folder_that_is_gone_is_not_listed_as_empty() {
    let folder = TempDir::new().unwrap();

    let problem = list_folder(&folder.path().join("gone")).unwrap_err();

    assert!(
        format!("{problem:?}").contains("No such file"),
        "{problem:?}"
    );
}
