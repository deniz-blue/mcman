mod common;

use common::Editor;
use serde_json::{json, Value};

const PACK: &str = "platform minecraft version=\"1.21.1\"
platform fabric loader=\"0.16.10\"
dir mods {
    use modrinth sodium version=\"OldSod13\" // fast
}
";

fn whole_file() -> Value {
    json!({ "start": { "line": 0, "character": 0 }, "end": { "line": 99, "character": 0 } })
}

fn actions_on(editor: &mut Editor, text: &str, line: u32) -> Vec<Value> {
    editor.open(text);
    let here = json!({ "line": line, "character": 8 });
    let found = editor.request(
        "textDocument/codeAction",
        json!({
            "textDocument": { "uri": editor.uri() },
            "range": { "start": here, "end": here },
            "context": { "diagnostics": [] },
        }),
    );

    found.as_array().cloned().unwrap_or_default()
}

fn titles(actions: &[Value]) -> Vec<&str> {
    actions
        .iter()
        .filter_map(|action| action["title"].as_str())
        .collect()
}

fn applied(editor: &Editor, text: &str, actions: &[Value], title: &str) -> String {
    let action = actions
        .iter()
        .find(|action| action["title"] == title)
        .unwrap_or_else(|| panic!("no `{title}` in {:?}", titles(actions)));
    let edit = &action["edit"]["changes"][editor.uri()][0];
    let offset = |end: &str| {
        let position = &edit["range"][end];
        let line = position["line"].as_u64().expect("a line") as usize;
        let before: usize = text.split_inclusive('\n').take(line).map(str::len).sum();

        before + position["character"].as_u64().expect("a character") as usize
    };
    let mut changed = text.to_owned();
    changed.replace_range(
        offset("start")..offset("end"),
        edit["newText"].as_str().expect("new text"),
    );

    changed
}

#[test]
fn a_project_that_does_not_exist_is_reported_after_a_pause() {
    let mut editor = Editor::with_modrinth();

    let at_once = editor.open("target out\nuse modrinth nope\n");
    let later = editor.diagnostics();

    assert!(at_once.is_empty(), "{at_once:?}");
    assert_eq!(later[0]["message"], "Modrinth has no project `nope`");
}

#[test]
fn a_mod_with_only_betas_is_warned_about_until_betas_are_asked_for() {
    let warned = |line: &str| {
        let mut editor = Editor::with_modrinth();
        editor.open(&format!("target out\n{line}\nuse modrinth nope\n"));

        editor
            .diagnostics()
            .iter()
            .filter_map(|found| found["message"].as_str())
            .any(|message| message.starts_with("`nightly` has only early versions"))
    };

    assert!(warned("use modrinth nightly"));
    assert!(!warned("use modrinth nightly channel=beta"));
}

#[test]
fn hovering_a_mod_with_only_betas_agrees_with_its_warning() {
    let shown = |line: &str| {
        let mut editor = Editor::with_modrinth();
        let found = editor.at_cursor("textDocument/hover", &format!("target out\n{line}\n"));

        found["contents"]["value"]
            .as_str()
            .expect("markdown")
            .to_owned()
    };

    let release_wanted = shown("use modrinth nig|htly");
    assert!(
        release_wanted.contains("only early versions fit this pack"),
        "{release_wanted}"
    );
    let beta_wanted = shown("use modrinth nig|htly channel=beta");
    assert!(
        beta_wanted.contains("latest that fits: `1.0-beta`"),
        "{beta_wanted}"
    );
}

#[test]
fn beta_written_as_a_version_is_reported_with_the_property_to_write() {
    let mut editor = Editor::with_modrinth();
    editor.open("target out\nuse modrinth nightly version=beta\n");

    let messages: Vec<String> = editor
        .diagnostics()
        .iter()
        .filter_map(|found| found["message"].as_str().map(str::to_owned))
        .collect();

    assert!(
        messages.contains(&"`nightly` has no version `beta`; write channel=beta".to_owned()),
        "{messages:?}"
    );
}

#[test]
fn a_warning_about_a_pack_without_a_platform_names_no_empty_one() {
    let mut editor = Editor::with_modrinth();
    editor.open("target out\nuse modrinth nightly\nuse modrinth nope\n");

    let messages: Vec<String> = editor
        .diagnostics()
        .iter()
        .filter_map(|found| found["message"].as_str().map(str::to_owned))
        .collect();

    assert!(
        messages.contains(
            &"`nightly` has only early versions; write channel=\"beta\" or \"alpha\"".to_owned()
        ),
        "{messages:?}"
    );
}

#[test]
fn a_newer_version_is_hinted_after_a_pinned_id() {
    let mut editor = Editor::with_modrinth();
    editor.open(PACK);

    let hints = editor.request(
        "textDocument/inlayHint",
        json!({ "textDocument": { "uri": editor.uri() }, "range": whole_file() }),
    );

    assert_eq!(hints[0]["label"], "0.8.13  ↑ 0.8.15");
    assert_eq!(hints[0]["position"]["line"], 3);
}

#[test]
fn hovering_a_mod_shows_it_and_what_is_newer() {
    let mut editor = Editor::with_modrinth();

    let found = editor.at_cursor("textDocument/hover", &PACK.replace("sodium ", "sod|ium "));

    let text = found["contents"]["value"].as_str().expect("markdown");
    assert!(text.contains("**Sodium**"), "{text}");
    assert!(
        text.contains("on `0.8.13` (2026-08-28) · newer: `0.8.15` (2026-12-08)"),
        "{text}"
    );
    assert!(
        text.contains("https://modrinth.com/project/sodium"),
        "{text}"
    );
}

#[test]
fn versions_are_offered_by_number_and_written_as_ids() {
    let mut editor = Editor::with_modrinth();

    let found = editor.at_cursor("textDocument/completion", &PACK.replace("OldSod13", "|"));

    let latest = found["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["label"] == "0.8.15")
        .expect("the latest version");
    assert_eq!(latest["textEdit"]["newText"], "\"NewSod15\"");
}

#[test]
fn mods_are_offered_by_name_as_they_are_typed() {
    let mut editor = Editor::with_modrinth();

    let found = editor.completions("use modrinth sod|\n");

    assert!(found.contains(&"Sodium".to_owned()), "{found:?}");
}

#[test]
fn a_pinned_entry_is_updated_and_keeps_its_comment() {
    let mut editor = Editor::with_modrinth();

    let actions = actions_on(&mut editor, PACK, 3);
    let updated = applied(&editor, PACK, &actions, "Update sodium to 0.8.15");

    assert_eq!(updated, PACK.replace("OldSod13", "NewSod15"));
}

#[test]
fn a_pin_can_be_taken_off() {
    let mut editor = Editor::with_modrinth();

    let actions = actions_on(&mut editor, PACK, 3);
    let unpinned = applied(&editor, PACK, &actions, "Unpin sodium");

    assert_eq!(unpinned, PACK.replace(" version=\"OldSod13\"", ""));
}

#[test]
fn a_floating_entry_can_be_pinned() {
    let mut editor = Editor::with_modrinth();
    let floating = PACK.replace(" version=\"OldSod13\"", "");

    let actions = actions_on(&mut editor, &floating, 3);
    let pinned = applied(&editor, &floating, &actions, "Pin sodium to 0.8.15");

    assert_eq!(pinned, PACK.replace("\"OldSod13\"", "NewSod15"));
}

#[test]
fn a_missing_dependency_is_added_beside_the_mod_that_needs_it() {
    let mut editor = Editor::with_modrinth();

    let actions = actions_on(&mut editor, PACK, 3);
    let added = applied(&editor, PACK, &actions, "Add what sodium needs: Fabric API");

    assert!(
        added.contains("// fast\n    use modrinth fabric-api"),
        "{added}"
    );
}

#[test]
fn a_line_in_the_root_is_looked_up_with_the_loaders_of_the_groups() {
    let mut editor = Editor::with_modrinth();
    editor.open(
        "platform minecraft version=\"1.21.1\"
group {
    platform paper
    target server
}
use modrinth sodium
use modrinth nope
",
    );

    let messages: Vec<String> = editor
        .diagnostics()
        .iter()
        .filter_map(|found| found["message"].as_str().map(str::to_owned))
        .collect();

    assert!(
        messages.contains(
            &"no version of `sodium` is for Minecraft 1.21.1 on paper or spigot or bukkit"
                .to_owned()
        ),
        "{messages:?}"
    );
}
