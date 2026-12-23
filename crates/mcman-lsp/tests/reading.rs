mod common;

use common::Editor;
use serde_json::json;

const PACK: &str = "// the pack\ndir mods meta:side=client {\n    use modrinth sodium // fast\n}\n";

#[test]
fn hovering_a_property_says_what_it_means() {
    let mut editor = Editor::start();

    let found = editor.at_cursor("textDocument/hover", "dir mods meta:si|de=client {\n}\n");

    let text = found["contents"]["value"].as_str().expect("markdown");
    assert!(
        text.contains("put it on the `client` or the `server` only"),
        "{text}"
    );
}

#[test]
fn hovering_an_addon_type_describes_it() {
    let mut editor = Editor::start();

    let found = editor.at_cursor("textDocument/hover", "use |file a.jar\n");

    let text = found["contents"]["value"].as_str().expect("markdown");
    assert!(text.contains("adds one of your files"), "{text}");
}

#[test]
fn symbols_and_folding_follow_the_blocks() {
    let mut editor = Editor::start();
    editor.open(PACK);
    let file = json!({ "textDocument": { "uri": editor.uri() } });

    let symbols = editor.request("textDocument/documentSymbol", file.clone());
    let folding = editor.request("textDocument/foldingRange", file);

    assert_eq!(symbols[0]["name"], "dir mods");
    assert_eq!(symbols[0]["children"][0]["name"], "use modrinth sodium");
    assert_eq!(folding, json!([{ "startLine": 1, "endLine": 2 }]));
}

#[test]
fn a_local_file_can_be_opened_from_its_entry() {
    let mut editor = Editor::start();
    std::fs::write(editor.folder.path().join("mine.jar"), "jar").expect("a file");

    let found = editor.at_cursor("textDocument/definition", "use file mine|.jar\n");

    assert!(found["uri"]
        .as_str()
        .is_some_and(|uri| uri.ends_with("mine.jar")));
}

#[test]
fn a_mod_and_its_pinned_version_link_to_their_pages() {
    let mut editor = Editor::start();
    editor.open("use modrinth sodium version=NewSod15\nuse github \"kdl-org/kdl-rs\"\n");

    let found = editor.request(
        "textDocument/documentLink",
        json!({ "textDocument": { "uri": editor.uri() } }),
    );

    let pages: Vec<&str> = found
        .as_array()
        .expect("links")
        .iter()
        .filter_map(|link| link["target"].as_str())
        .collect();
    assert_eq!(
        pages,
        [
            "https://modrinth.com/project/sodium",
            "https://modrinth.com/project/sodium/version/NewSod15",
            "https://github.com/kdl-org/kdl-rs",
        ]
    );
}
