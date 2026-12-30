mod common;

use common::*;
use mcman_editing::platform_versions::PlatformVersion;
use mcman_model::{manifest::TargetType, platform::PlatformKind};
use mcman_tui::{App, IconSet, Page, Reply, WorkerRequest};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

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
        "21.1.200",
        "🧙 base/pack.toml",
        "mods/",
        "sodium",
        "📡 live",
        "./live",
    ] {
        assert!(screen.contains(wanted), "{wanted}: {screen}");
    }
}

#[test]
fn every_target_type_has_an_icon_that_takes_the_place_of_its_name() {
    let manifest: String = TargetType::ALL
        .iter()
        .map(|kind| format!("target t{0} type={0}\n", kind.type_name()))
        .collect();
    let manifest = format!("meta name=\"neko\"\n{manifest}");
    let row_of = |screen: &str, kind: TargetType| {
        let name = format!("t{}", kind.type_name());
        let row = screen.lines().find(|line| line.contains(&name));
        row.unwrap_or_default().trim().to_owned()
    };

    let screen = render(&mut app_of(&manifest, "mcman.kdl".as_ref()), SIZE);
    for (kind, icon) in TargetType::ALL
        .into_iter()
        .zip(["📁", "💻", "📡", "🧙", "🥸", "🔥", "🧺", "🔁"])
    {
        let row = row_of(&screen, kind);
        let start = format!("📤 {icon} t{} ", kind.type_name());
        assert!(row.starts_with(&start), "{row}");
    }

    let mut plain = with_icons(app_of(&manifest, "mcman.kdl".as_ref()), IconSet::Plain);
    let screen = render(&mut plain, SIZE);
    for kind in TargetType::ALL {
        let row = row_of(&screen, kind);
        assert!(row.ends_with(kind.type_name()), "{row}");
    }
}

#[test]
fn a_folder_has_a_page_that_says_what_goes_with_it() {
    let mut app = app();
    on_row(&mut app, MODS);
    keys(&mut app, "e");

    let screen = render(&mut app, SIZE);
    for wanted in ["folder", "side", "overwrite", "Delete with 1 addon"] {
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
    assert!(matches!(app.page(), Page::Entry(_)));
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
            WorkerRequest::PlatformVersions(wanted) => Some(wanted),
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
fn a_pasted_version_is_the_one_that_gets_picked() {
    let mut app = app();
    on_row(&mut app, NEOFORGE);
    press(&mut app, &[KeyCode::Enter, KeyCode::Down, KeyCode::Enter]);
    versions(&mut app, &["21.1.251", "21.1.200", "21.1.100"]);
    press(&mut app, &[KeyCode::End]);
    app.on_paste("21.1.251");
    press(&mut app, &[KeyCode::Enter]);

    assert!(changed_text(&app).contains("platform neoforge loader=\"21.1.251\""));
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

fn title_line(app: &mut App) -> String {
    render(app, SIZE)
        .lines()
        .next()
        .unwrap_or_default()
        .to_owned()
}

#[test]
fn minecraft_is_a_row_like_the_other_platforms() {
    let mut app = app();
    let screen = render(&mut app, SIZE);

    assert!(!title_line(&mut app).contains("1.21.1"), "{screen}");
    let rows: Vec<&str> = screen.lines().skip(2).take(2).collect();
    assert!(rows[0].contains("🟩 minecraft"), "{screen}");
    assert!(rows[0].contains("1.21.1"), "{screen}");
    assert!(rows[1].contains("neoforge"), "{screen}");

    on_row(&mut app, MODS);
    keys(&mut app, "e");
    let page = render(&mut app, SIZE);
    assert!(title_line(&mut app).contains("1.21.1 · neoforge"), "{page}");
}

#[test]
fn a_platform_row_has_its_kind_and_then_its_logo_wherever_it_is_listed() {
    let wide = (130, 30);
    let mut app = app();
    let tree = render(&mut app, SIZE);
    assert!(tree.contains("🥞 🟩 minecraft"), "{tree}");
    assert!(tree.contains("🥞 🦊 neoforge"), "{tree}");

    on_row(&mut app, NEOFORGE);
    let panel = render(&mut app, wide);
    assert_eq!(panel.matches("🥞 🦊 neoforge").count(), 2, "{panel}");

    press(&mut app, &[KeyCode::Enter]);
    let page = title_line(&mut app);
    assert!(page.contains("🥞 🦊 neoforge"), "{page}");

    press(&mut app, &[KeyCode::Enter]);
    let kinds = render(&mut app, SIZE);
    assert!(kinds.contains("🥞 🧵 fabric"), "{kinds}");

    press(&mut app, &[KeyCode::Esc, KeyCode::Esc, KeyCode::Home]);
    keys(&mut app, "ap");
    let offered = render(&mut app, SIZE);
    assert!(offered.contains("🥞 🧵 fabric"), "{offered}");
}

#[test]
fn a_new_target_is_a_server_once_one_is_a_client_by_type_and_not_by_name() {
    let added = |manifest: &str| {
        let mut app = app_of(manifest, "mcman.kdl".as_ref());
        press(&mut app, &[KeyCode::Home]);
        keys(&mut app, "at");
        press(&mut app, &[KeyCode::Enter, KeyCode::Enter]);

        changed_text(&app)
    };

    let beside_a_client = added("platform neoforge\ntarget pack path=\"./p\" type=client\n");
    assert!(beside_a_client.contains("type=server"), "{beside_a_client}");

    let beside_files = added("platform neoforge\ntarget client path=\"./c\" type=files\n");
    assert!(beside_files.contains("type=client"), "{beside_files}");
}

#[test]
fn the_minecraft_version_is_changed_on_its_own_page() {
    let mut app = app();
    on_row(&mut app, MINECRAFT);
    press(&mut app, &[KeyCode::Enter, KeyCode::Down, KeyCode::Enter]);
    assert!(matches!(app.page(), Page::Pick(_)));
    assert!(title_line(&mut app).contains("minecraft"));

    keys(&mut app, "1.21.4");
    press(&mut app, &[KeyCode::Enter]);

    assert!(changed_text(&app).contains("platform minecraft version=\"1.21.4\""));
    assert!(title_line(&mut app).contains("1.21.4"));
}

#[test]
fn minecraft_moves_like_any_row() {
    let mut app = app_of(
        "platform minecraft version=\"1.21.1\"\nplatform neoforge\n",
        "mcman.kdl".as_ref(),
    );
    press(&mut app, &[KeyCode::Home, KeyCode::Down]);
    app.on_key(KeyEvent::new(KeyCode::Down, KeyModifiers::ALT));

    assert!(
        changed_text(&app).starts_with("platform neoforge\nplatform minecraft version=\"1.21.1\"")
    );
}

#[test]
fn a_platform_declared_above_or_below_is_not_offered_again() {
    let manifest = "platform neoforge\ngroup old {\n\tplatform minecraft version=\"1.20.1\"\n\ttarget client path=\"./c\"\n}\n";
    let mut top = app_of(manifest, "mcman.kdl".as_ref());
    press(&mut top, &[KeyCode::Home]);
    keys(&mut top, "ap");
    let offered = render(&mut top, SIZE);
    assert!(offered.contains("fabric"), "{offered}");
    assert!(!offered.contains("🟩 minecraft  "), "{offered}");
    assert!(!offered.contains("🦊 neoforge  "), "{offered}");

    let mut inside = app_of(manifest, "mcman.kdl".as_ref());
    press(&mut inside, &[KeyCode::Home, KeyCode::Down, KeyCode::Down]);
    keys(&mut inside, "ap");
    let offered = render(&mut inside, SIZE);
    assert!(offered.contains("fabric"), "{offered}");
    assert!(!offered.contains("NeoForge mods"), "{offered}");
}

#[test]
fn an_empty_project_starts_on_the_title_line() {
    let mut app = app_of("meta name=\"empty\"\n", "mcman.kdl".as_ref());
    let screen = render(&mut app, SIZE);
    let hints = screen.lines().last().unwrap_or_default();

    assert!(hints.contains("enter edit"), "{screen}");
    assert!(hints.contains("add"), "{screen}");
    keys(&mut app, "a");
    assert!(matches!(app.page(), Page::AddMenu(_)));
}

#[test]
fn the_title_line_is_reached_from_the_first_row_or_by_a_click() {
    let mut app = app();
    press(&mut app, &[KeyCode::Home, KeyCode::Down, KeyCode::Up]);
    press(&mut app, &[KeyCode::Left, KeyCode::Enter]);
    assert!(matches!(app.page(), Page::Entry(_)));

    press(&mut app, &[KeyCode::Esc, KeyCode::End]);
    click(&mut app, SIZE, "neko");
    assert!(matches!(app.page(), Page::Tree));
    click(&mut app, SIZE, "neko");
    assert!(matches!(app.page(), Page::Entry(_)));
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
    assert!(screen.contains("deleted server with 1 target"), "{screen}");
}

#[test]
fn a_platform_or_format_named_like_an_addon_source_is_still_added() {
    let manifest = "platform minecraft version=\"1.21.1\"\nplatform neoforge\n";
    let mut app = app_of(manifest, "mcman.kdl".as_ref());
    press(&mut app, &[KeyCode::Home]);
    keys(&mut app, "ap");
    press(&mut app, &[KeyCode::Enter]);
    assert!(
        changed_text(&app).contains("platform fabric"),
        "{}",
        render(&mut app, SIZE)
    );

    press(&mut app, &[KeyCode::Home]);
    keys(&mut app, "at");
    press(
        &mut app,
        &[KeyCode::End, KeyCode::Up, KeyCode::Up, KeyCode::Enter],
    );
    assert!(
        matches!(app.page(), Page::Naming(_)),
        "{}",
        render(&mut app, SIZE)
    );
    assert!(changed_text(&app).contains("type=curseforge"));
}
