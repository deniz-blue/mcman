mod common;

use common::Editor;
use serde_json::json;

#[test]
fn node_names_follow_where_the_cursor_is() {
    let mut editor = Editor::start();
    let at_the_top = editor.completions("|\n");
    assert!(
        at_the_top.contains(&"platform".to_owned()),
        "{at_the_top:?}"
    );

    let in_a_folder = editor.completions("dir mods {\n    |\n}\n");
    assert_eq!(in_a_folder, ["dir", "use", "package"]);
}

#[test]
fn an_unclosed_block_still_completes() {
    let mut editor = Editor::start();

    let found = editor.completions("dir mods {\n    use modrinth sodium\n    |");

    assert_eq!(found, ["dir", "use", "package"]);
}

#[test]
fn an_addon_type_comes_after_use() {
    let mut editor = Editor::start();

    let found = editor.completions("use |\n");

    assert!(found.contains(&"modrinth".to_owned()), "{found:?}");
    assert!(found.contains(&"folder".to_owned()), "{found:?}");
}

#[test]
fn properties_already_written_are_not_offered_again() {
    let mut editor = Editor::start();

    let found = editor.completions("use modrinth sodium meta:side=client |\n");

    assert!(found.contains(&"version=".to_owned()), "{found:?}");
    assert!(!found.contains(&"meta:side=".to_owned()), "{found:?}");
}

#[test]
fn a_version_and_a_channel_are_not_offered_together() {
    let mut editor = Editor::start();

    let neither = editor.completions("use modrinth sodium |\n");
    let beside_a_version = editor.completions("use modrinth sodium version=\"1.0\" |\n");
    let beside_a_channel = editor.completions("use modrinth sodium channel=beta |\n");

    assert!(neither.contains(&"version=".to_owned()), "{neither:?}");
    assert!(neither.contains(&"channel=".to_owned()), "{neither:?}");
    assert!(
        !beside_a_version.contains(&"channel=".to_owned()),
        "{beside_a_version:?}"
    );
    assert!(
        !beside_a_channel.contains(&"version=".to_owned()),
        "{beside_a_channel:?}"
    );
}

#[test]
fn channels_are_listed_for_channel_and_not_for_version() {
    let mut editor = Editor::start();

    assert_eq!(
        editor.completions("use curseforge jei channel=|\n"),
        ["release", "beta", "alpha"]
    );
    assert_eq!(
        editor.completions("use curseforge jei version=|\n"),
        ["latest"]
    );
}

#[test]
fn closed_values_are_listed() {
    let mut editor = Editor::start();

    assert_eq!(
        editor.completions("use modrinth sodium meta:side=|\n"),
        ["client", "server", "both"]
    );
    let targets = editor.completions("target out type=|\n");
    assert!(targets.contains(&"mrpack".to_owned()), "{targets:?}");
}

#[test]
fn a_loader_asks_for_server_or_client() {
    let mut editor = Editor::start();

    let kinds = editor.completions("use neoforge |\n");
    let client = editor.completions("use fabric client |\n");
    let server = editor.completions("use fabric server |\n");

    assert!(
        kinds.contains(&"server".to_owned()) && kinds.contains(&"client".to_owned()),
        "{kinds:?}"
    );
    assert!(!client.contains(&"installer=".to_owned()), "{client:?}");
    assert!(server.contains(&"installer=".to_owned()), "{server:?}");
}

#[test]
fn a_side_is_only_offered_for_packwiz() {
    let mut editor = Editor::start();

    let plain = editor.completions("target out |\n");
    let packwiz = editor.completions("target out type=packwiz |\n");

    assert!(!plain.contains(&"side=".to_owned()), "{plain:?}");
    assert!(packwiz.contains(&"side=".to_owned()), "{packwiz:?}");
}

#[test]
fn files_beside_the_manifest_are_listed() {
    let mut editor = Editor::start();
    std::fs::create_dir(editor.folder.path().join("jars")).expect("a folder");
    std::fs::write(editor.folder.path().join("jars/mine.jar"), "jar").expect("a file");

    let found = editor.completions("use file \"jars/|\"\n");

    assert_eq!(found, ["mine.jar"]);
}

#[test]
fn the_typed_word_is_replaced_whole_after_non_ascii_text() {
    let mut editor = Editor::start();

    let found = editor.at_cursor("textDocument/completion", "/* 🎉 */ use mod|\n");
    let edit = &found["items"][0]["textEdit"];

    assert_eq!(
        edit["range"]["start"],
        json!({ "line": 0, "character": 13 })
    );
    assert_eq!(edit["range"]["end"], json!({ "line": 0, "character": 16 }));
}

#[test]
fn nothing_is_offered_inside_a_comment() {
    let mut editor = Editor::start();

    assert!(editor.completions("use modrinth sodium // |\n").is_empty());
}

#[test]
fn every_choice_stays_listed_on_a_whole_value() {
    let mut editor = Editor::start();

    let found = editor.at_cursor("textDocument/completion", "target out type=server|\n");

    let filtered_by: Vec<&str> = found["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|item| item["filterText"].as_str())
        .collect();
    assert_eq!(filtered_by, ["server"; 8]);
}

#[test]
fn an_include_block_completes_what_goes_in_it() {
    let mut editor = Editor::start();

    let found = editor.completions("include mrpack {\n    |\n}\n");

    assert_eq!(found, ["use", "exclude"]);
}
