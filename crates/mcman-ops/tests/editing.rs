use std::{fs, os::unix::fs::PermissionsExt, path::Path, sync::Arc};

use mcman_edit::{Edit, EntryId, FileChange};
use mcman_ops::{
    context::AppContext,
    editing::{open_pack, pack_at, plan_save, write_changes, PackFile},
};
use mcman_store::Store;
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

fn change(path: &Path, before: Option<&str>, after: &str) -> FileChange {
    FileChange {
        path: path.to_owned(),
        before: before.map(str::to_owned),
        after: Some(after.to_owned()),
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
