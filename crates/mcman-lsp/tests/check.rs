mod common;

use std::{io::Write, sync::Arc};

use common::Editor;
use mcman_ops::{
    check::check_targets,
    context::AppContext,
    resolve::{project::Project, selection::TargetSelection},
};
use mcman_output::TaskReporter;
use mcman_store::Store;
use serde_json::{json, Value};
use zip::{write::FileOptions, ZipWriter};

const PACK: &str = r#"platform minecraft version="1.21.1"
platform fabric loader="0.16.0"

dir mods {
    use file "jars/a.jar"
}
target server path="build/server" type=server
target client path="build/client" type=client
"#;

fn write_jar(editor: &Editor, name: &str, fabric_mod: &str) {
    let folder = editor.folder.path().join("jars");
    std::fs::create_dir_all(&folder).expect("a folder for jars");
    let file = std::fs::File::create(folder.join(name)).expect("a jar");
    let mut jar = ZipWriter::new(file);
    jar.start_file("fabric.mod.json", FileOptions::default())
        .expect("starts a file");
    jar.write_all(fabric_mod.as_bytes())
        .expect("writes into the jar");
    jar.finish().expect("finishes the jar");
}

fn lock(editor: &Editor, manifest: &str) {
    let path = editor.folder.path().join("mcman.kdl");
    std::fs::write(&path, manifest).expect("writes the manifest");

    tokio::runtime::Runtime::new()
        .expect("a runtime")
        .block_on(async {
            let store = Store::open(editor.folder.path().join(".store"))
                .await
                .expect("a store");
            let project = Project::load(path).await.expect("the manifest loads");
            check_targets(
                &AppContext::new(Arc::new(store)),
                &project,
                &TargetSelection::All,
                &TaskReporter::silent(),
            )
            .await
            .expect("checks")
        });
}

fn locked_pack_missing_a_dependency() -> Editor {
    let editor = Editor::start();
    write_jar(
        &editor,
        "a.jar",
        r#"{"schemaVersion": 1, "id": "a", "version": "1.0", "depends": {"fabric-api": "*"}}"#,
    );
    lock(&editor, PACK);

    editor
}

fn open_and_check(editor: &mut Editor) -> Vec<Value> {
    assert_eq!(editor.open(PACK), Vec::<Value>::new());

    editor.diagnostics()
}

fn lines(found: &[Value]) -> Vec<u64> {
    found
        .iter()
        .filter_map(|diagnostic| diagnostic["range"]["start"]["line"].as_u64())
        .collect()
}

#[test]
fn a_finding_sits_on_the_node_that_brought_the_mod() {
    let mut editor = locked_pack_missing_a_dependency();

    let found = open_and_check(&mut editor);

    assert_eq!(
        found,
        [json!({
            "range": {
                "start": { "line": 4, "character": 4 },
                "end": { "line": 4, "character": 25 },
            },
            "severity": 1,
            "source": "mcman",
            "message": "a needs fabric-api, which is missing\nin server, client",
        })]
    );
}

#[test]
fn a_finding_follows_its_line_until_that_line_is_edited() {
    let mut editor = locked_pack_missing_a_dependency();
    open_and_check(&mut editor);

    let below = PACK.replace("\ndir mods", "\n// mods\n\ndir mods");
    assert_eq!(lines(&editor.change(&below)), [6]);

    let edited = below.replace("jars/a.jar\"", "jars/a.jar\" meta:side=both");
    assert_eq!(lines(&editor.change(&edited)), Vec::<u64>::new());
}

#[test]
fn saving_evaluates_the_file_again() {
    let mut editor = locked_pack_missing_a_dependency();
    open_and_check(&mut editor);

    let server_only = PACK.replace("jars/a.jar\"", "jars/a.jar\" meta:side=client");
    editor.change(&server_only);
    let found = editor.save();

    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0]["message"]
            .as_str()
            .is_some_and(|message| message.ends_with("\nin client")),
        "{found:?}"
    );
}

#[test]
fn saving_a_file_the_lock_does_not_cover_drops_the_findings() {
    let mut editor = locked_pack_missing_a_dependency();
    open_and_check(&mut editor);
    write_jar(
        &editor,
        "b.jar",
        r#"{"schemaVersion": 1, "id": "b", "version": "1.0"}"#,
    );

    let added = PACK.replace("dir mods {\n", "dir mods {\n    use file \"jars/b.jar\"\n");
    assert_eq!(lines(&editor.change(&added)), [5]);

    assert_eq!(editor.save(), Vec::<Value>::new());
}
