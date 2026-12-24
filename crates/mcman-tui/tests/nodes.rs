mod common;

use common::*;
use mcman_model::platform::PlatformKind;
use mcman_ops::editing::PlatformVersion;
use mcman_tui::{App, Command, Page, Reply};
use ratatui::crossterm::event::KeyCode;

const SIZE: (u16, u16) = (80, 24);

const NODES: &str = r#"meta name="neko" version="1.0"
platform minecraft version="1.21.1"
platform neoforge loader="21.1.200"
include packwiz "base/pack.toml"
dir mods {
	use modrinth sodium
}
group server {
	target live path="./live" type=server
}
"#;

fn app() -> App {
    app_of(NODES, "mcman.kdl".as_ref())
}

fn on_row(app: &mut App, row: usize) {
    press(app, &[KeyCode::Home]);
    press(app, &vec![KeyCode::Down; row]);
}

const MINECRAFT: usize = 1;
const NEOFORGE: usize = 2;
const INCLUDE_ONCE_NEOFORGE_MOVED: usize = 2;
const MODS: usize = 4;
const GROUP: usize = 6;
const TARGET: usize = 7;

#[test]
fn every_node_is_a_row_with_what_it_is() {
    let mut app = app();
    let screen = render(&mut app, SIZE);

    for wanted in [
        "neko",
        "1.0",
        "minecraft",
        "21.1.200",
        "base/pack.toml",
        "packwiz",
        "mods/",
        "sodium",
        "server",
        "./live",
    ] {
        assert!(screen.contains(wanted), "{wanted}: {screen}");
    }
}

#[test]
fn a_folder_has_a_page_that_says_what_goes_with_it() {
    let mut app = app();
    on_row(&mut app, MODS);
    keys(&mut app, "e");

    let screen = render(&mut app, SIZE);
    for wanted in ["folder", "side", "overwrite", "Remove with 1 addon"] {
        assert!(screen.contains(wanted), "{wanted}: {screen}");
    }
}

#[test]
fn a_type_is_picked_from_the_types_there_are() {
    let mut app = app();
    on_row(&mut app, TARGET);
    press(
        &mut app,
        &[KeyCode::Enter, KeyCode::Down, KeyCode::Down, KeyCode::Enter],
    );
    assert!(matches!(app.page(), Page::Pick(_)));
    assert!(render(&mut app, SIZE).contains("curseforge"));
    press(&mut app, &[KeyCode::Down, KeyCode::Down, KeyCode::Enter]);

    assert!(changed_text(&app).contains("target live path=\"./live\" type=mrpack"));
    assert!(matches!(app.page(), Page::Entry(_)));
}

fn versions(app: &mut App, listed: &[&str]) {
    let wanted = app
        .take_commands(std::time::Instant::now())
        .into_iter()
        .find_map(|command| match command {
            Command::PlatformVersions(wanted) => Some(wanted),
            _ => None,
        })
        .unwrap();
    assert_eq!(wanted.platform, PlatformKind::NeoForge);
    assert_eq!(wanted.minecraft.as_deref(), Some("1.21.1"));

    let found = listed
        .iter()
        .map(|version| PlatformVersion {
            version: (*version).to_owned(),
            note: "",
        })
        .collect();
    app.on_reply(Reply::PlatformVersions(wanted, Ok(found)));
}

#[test]
fn a_loader_version_is_picked_from_the_list_for_the_minecraft_version() {
    let mut app = app();
    on_row(&mut app, NEOFORGE);
    press(&mut app, &[KeyCode::Enter, KeyCode::Down, KeyCode::Enter]);
    versions(&mut app, &["21.1.251", "21.1.200"]);
    press(&mut app, &[KeyCode::Up, KeyCode::Enter]);

    assert!(changed_text(&app).contains("platform neoforge loader=\"21.1.251\""));
}

#[test]
fn a_version_that_is_not_listed_can_be_typed() {
    let mut app = app();
    on_row(&mut app, NEOFORGE);
    press(&mut app, &[KeyCode::Enter, KeyCode::Down, KeyCode::Enter]);
    versions(&mut app, &["21.1.251"]);
    keys(&mut app, "21.1.9-beta");
    press(&mut app, &[KeyCode::Enter]);

    assert!(changed_text(&app).contains("loader=\"21.1.9-beta\""));
}

#[test]
fn r_renames_the_row_under_the_cursor() {
    let mut app = app();
    on_row(&mut app, GROUP);
    keys(&mut app, "r");
    press(&mut app, &[KeyCode::Backspace; 6]);
    keys(&mut app, "live");
    press(&mut app, &[KeyCode::Enter]);

    assert!(changed_text(&app).contains("group live {"));
}

#[test]
fn a_platform_row_is_moved_and_removed_like_any_other() {
    let mut app = app();
    on_row(&mut app, NEOFORGE);
    keys(&mut app, "m");
    on_row(&mut app, GROUP);
    press(&mut app, &[KeyCode::Enter]);

    let moved = changed_text(&app);
    assert!(
        moved.contains("type=server\n\tplatform neoforge loader=\"21.1.200\"\n}"),
        "{moved}"
    );

    on_row(&mut app, INCLUDE_ONCE_NEOFORGE_MOVED);
    keys(&mut app, "d");
    assert!(!changed_text(&app).contains("include packwiz"));
    undo(&mut app);
    assert!(changed_text(&app).contains("include packwiz"));
}

#[test]
fn removing_what_the_rest_needs_is_refused_and_says_why() {
    let mut app = app();
    on_row(&mut app, MINECRAFT);
    keys(&mut app, "d");

    assert!(app.document().changes().is_empty());
    let screen = render(&mut app, SIZE);
    assert!(screen.contains("needs a `minecraft` platform"), "{screen}");
}

#[test]
fn removing_a_group_says_what_went_with_it() {
    let mut app = app();
    on_row(&mut app, GROUP);
    keys(&mut app, "d");

    let screen = render(&mut app, SIZE);
    assert!(screen.contains("removed server with 1 target"), "{screen}");
}
