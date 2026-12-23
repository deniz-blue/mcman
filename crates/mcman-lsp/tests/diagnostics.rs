mod common;

use common::Editor;
use serde_json::{json, Value};

fn messages(found: &[Value]) -> Vec<&str> {
    found
        .iter()
        .filter_map(|diagnostic| diagnostic["message"].as_str())
        .collect()
}

fn errors(found: &[Value]) -> Vec<Value> {
    found
        .iter()
        .filter(|diagnostic| diagnostic["severity"] == 1)
        .cloned()
        .collect()
}

#[test]
fn every_problem_is_reported_at_once() {
    let mut editor = Editor::start();
    let found = editor.open("bogus\nuse nowhere thing\nuse modrinth sodium colour=red\n");

    assert_eq!(errors(&found).len(), 3, "{:?}", messages(&found));
}

#[test]
fn a_fixed_file_has_no_errors() {
    let mut editor = Editor::start();
    assert!(!errors(&editor.open("bogus\n")).is_empty());

    assert!(errors(&editor.change("dir mods {\n}\n")).is_empty());
}

#[test]
fn columns_count_utf16_after_tabs_and_non_ascii_text() {
    let text = "// ü\r\ngroup \"🎉 büro\" {\r\n\t/* 🎉 */ bogus\r\n}\r\n";
    let mut editor = Editor::start();
    let found = errors(&editor.open(text));
    let range = &found[0]["range"];

    assert_eq!(editor.encoding(), "utf-16");
    assert_eq!(range["start"], json!({ "line": 2, "character": 10 }));
    assert_eq!(range["end"], json!({ "line": 2, "character": 15 }));
}

#[test]
fn columns_count_bytes_when_the_editor_offers_it() {
    let text = "/* 🎉 */ bogus\n";
    let mut editor = Editor::offering(&["utf-8", "utf-16"]);
    let found = errors(&editor.open(text));

    assert_eq!(editor.encoding(), "utf-8");
    assert_eq!(
        found[0]["range"]["start"],
        json!({ "line": 0, "character": 11 })
    );
}

#[test]
fn a_local_file_that_is_missing_is_marked() {
    let mut editor = Editor::start();
    std::fs::write(editor.folder.path().join("here.jar"), "jar").expect("a file");
    let found =
        errors(&editor.open("dir mods {\n    use file here.jar\n    use file gone.jar\n}\n"));

    assert_eq!(found.len(), 1, "{:?}", messages(&found));
    assert_eq!(found[0]["range"]["start"]["line"], 2);
}

#[test]
fn a_block_still_being_typed_is_one_error() {
    let mut editor = Editor::start();
    let found = errors(&editor.open("dir mods {\n    use modrinth sodium\n"));

    assert_eq!(found.len(), 1, "{:?}", messages(&found));
}
