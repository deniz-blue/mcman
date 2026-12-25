mod common;

use common::Editor;
use serde_json::{json, Value};

fn format_document(editor: &mut Editor) -> Value {
    let params = json!({
        "textDocument": { "uri": editor.uri() },
        "options": { "tabSize": 2, "insertSpaces": false },
    });

    editor.request("textDocument/formatting", params)
}

#[test]
fn format_document_changes_only_the_part_that_differs() {
    let mut editor = Editor::start();
    editor.open("dir mods {\n    use modrinth  \"sodium\" // fast\n}\n");

    let edits = format_document(&mut editor);

    assert_eq!(
        edits,
        json!([{
            "range": {
                "start": { "line": 1, "character": 17 },
                "end": { "line": 1, "character": 26 },
            },
            "newText": "sodium",
        }])
    );
}

#[test]
fn a_formatted_document_needs_no_edit_and_a_broken_one_gets_none() {
    let mut editor = Editor::start();

    editor.open("dir mods {\n    use modrinth sodium\n}\n");
    assert_eq!(format_document(&mut editor), json!([]));

    editor.change("dir mods {\n");
    assert_eq!(format_document(&mut editor), Value::Null);
}
