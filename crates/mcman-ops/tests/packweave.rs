use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use mcman_ops::project::targets;
use mcman_output::TaskReporter;
use mcman_resolve::{
    context::AppContext, project::Project, reuse::LockfileReuse, selection::TargetSelection,
};
use mcman_store::Store;
use tempfile::TempDir;

const STATE_FILE: &str = ".mcman.state.json";

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/packweave")
        .join(name)
}

fn files_in(folder: &Path) -> BTreeMap<PathBuf, String> {
    let everything = folder.join("**/*");
    glob::glob(everything.to_str().expect("a utf-8 path"))
        .expect("a valid pattern")
        .map(|found| found.expect("a readable entry"))
        .filter(|path| path.is_file() && !path.ends_with(STATE_FILE))
        .map(|path| {
            let text = std::fs::read_to_string(&path).expect("a text file");
            let relative = path.strip_prefix(folder).expect("inside the folder");
            (relative.to_owned(), text)
        })
        .collect()
}

async fn include_and_export(pack: &Path) -> BTreeMap<PathBuf, String> {
    let root = TempDir::new().expect("a temp dir");
    let manifest = format!(
        r#"
meta name="Fixture" version="1.2.3"
platform minecraft version="1.21.1"
platform fabric loader="0.16.10"
include packweave "{}"
target "pack" path="./out" type="packweave"
"#,
        pack.join("modpack.json").display()
    );
    let manifest_path = root.path().join("mcman.kdl");
    std::fs::write(&manifest_path, manifest).expect("writes the manifest");

    let store = Store::open(root.path().join("store"))
        .await
        .expect("the store opens");
    let context = AppContext::new(Arc::new(store));
    let project = Project::load(manifest_path)
        .await
        .expect("the manifest loads");
    targets::build(
        &context,
        &project,
        &TargetSelection::All,
        &LockfileReuse::Prefer,
        &TaskReporter::open(),
    )
    .await
    .expect("the project builds");

    files_in(&root.path().join("out"))
}

#[tokio::test]
async fn a_pack_written_by_packweave_keeps_everything_players_install() {
    let exported = include_and_export(&fixture("from-packweave")).await;

    assert_eq!(exported, files_in(&fixture("from-mcman")));
}

#[tokio::test]
async fn a_pack_written_by_mcman_is_exported_again_unchanged() {
    let exported = include_and_export(&fixture("from-mcman")).await;

    assert_eq!(exported, files_in(&fixture("from-mcman")));
}
