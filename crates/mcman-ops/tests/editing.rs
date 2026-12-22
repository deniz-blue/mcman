use std::{fs, path::Path};

use mcman_edit::{Edit, EntryId};
use mcman_ops::editing::{open_pack, pack_at, write_changes, PackFile};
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
