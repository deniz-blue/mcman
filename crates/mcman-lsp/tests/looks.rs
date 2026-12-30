mod common;

use std::{fs, path::Path};

use common::Editor;
use serde_json::{json, Value};

const HEALTHY: &str = r#"platform minecraft version="1.21.1"
platform fabric loader="0.16.10"
meta name="looks"
dir mods {
    use modrinth sodium version="OldSod13"
    use modrinth fabric-api
    use modrinth nightly
    use modrinth sodium meta:side=client
    use curseforge jei
    use github owner/repo tag="v1"
    use download "https://example.com/files/thing.jar"
    use file "./local.jar"
    use folder "./extras"
    package tools {
        use download "https://example.com/tool.zip"
        select "a.jar"
    }
}
group server {
    target server path="./server" type=server
}
use modrinth nope
"#;

const BROKEN: &str = r#"platform minecraft version="1.21.1"
dir mods meta:side=sideways {
    use modrinth
    use modrinth sodium channel=nightly
    use modrinth sodium unknown=2
    use file
    use nowhere thing
    frobnicate something
}
include nothing
target
use modrinth nope
"#;

const LOCK_OF_SODIUM: &str = r#"lock version=1
target server path="./server" type=server {
    platform fabric loader="0.16.10"
    platform minecraft version="1.21.1"
}
use modrinth sodium version="0.6.0" lock:dir=mods lock:targets=server {
    download "https://cdn.modrinth.com/data/SodiumId/versions/OldSod13/sodium.jar" sha1="1111111111111111111111111111111111111111" modrinth:project=SodiumId modrinth:slug=sodium modrinth:title=Sodium modrinth:version=OldSod13
}
"#;

fn asked(editor: &mut Editor, method: &str, params: Value) -> String {
    let found = editor.request(method, params);

    serde_json::to_string_pretty(&found).unwrap()
}

fn everything_said(editor: &mut Editor, text: &str) -> String {
    let at_once = editor.open(text);
    let later = editor.diagnostics();
    let uri = editor.uri();
    let whole =
        json!({ "start": { "line": 0, "character": 0 }, "end": { "line": 99, "character": 0 } });
    let mut said = format!(
        "=== problems\n{at_once:#?}\n=== problems after looking up\n{later:#?}\n=== hints\n{}\n",
        asked(
            editor,
            "textDocument/inlayHint",
            json!({ "textDocument": { "uri": uri }, "range": whole }),
        )
    );

    for (number, line) in text.lines().enumerate() {
        let indent = line.len() - line.trim_start().len();
        let words: Vec<usize> = line.match_indices(' ').map(|(at, _)| at + 1).collect();
        let second_word = words.iter().copied().find(|at| *at > indent);
        let mut columns = vec![indent];
        columns.extend(second_word);
        said.push_str(&format!("=== line {number}: {line}\n"));
        for column in columns {
            let here = json!({ "line": number, "character": column });
            let hover = asked(
                editor,
                "textDocument/hover",
                json!({ "textDocument": { "uri": uri }, "position": here }),
            );
            let actions = asked(
                editor,
                "textDocument/codeAction",
                json!({
                    "textDocument": { "uri": uri },
                    "range": { "start": here, "end": here },
                    "context": { "diagnostics": [] },
                }),
            );
            said.push_str(&format!("hover at {column}: {hover}\nactions: {actions}\n"));
        }
    }

    said
}

fn assert_looks(name: &str, text: &str, lock: Option<&str>) {
    let mut editor = Editor::with_modrinth();
    if let Some(lock) = lock {
        fs::write(editor.folder.path().join("mcman.lock"), lock).unwrap();
    }
    let said = everything_said(&mut editor, text)
        .replace(&editor.uri(), "<manifest>")
        .replace(&editor.folder.path().display().to_string(), "<root>");
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/looks/{name}.txt"));

    if std::env::var_os("UPDATE_LOOKS").is_some() {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, said).unwrap();
    } else {
        let expected = fs::read_to_string(&path).unwrap();
        assert!(
            said == expected,
            "`{name}` looks different, UPDATE_LOOKS=1 writes it again\n{said}"
        );
    }
}

#[test]
fn a_manifest() {
    assert_looks("manifest", HEALTHY, Some(LOCK_OF_SODIUM));
}

#[test]
fn a_broken_manifest() {
    assert_looks("manifest_broken", BROKEN, None);
}
