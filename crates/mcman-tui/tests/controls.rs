mod common;

use common::*;
use mcman_ops::editing::{LockedVersions, OpenPack, PackFile};
use mcman_tui::{App, Command, Page, Reply};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

const SIZE: (u16, u16) = (80, 24);

const PACK: &str = r#"platform minecraft version="1.21.1"
platform neoforge
meta name="neko"

dir mods {
	use modrinth sodium
	use modrinth iris
}
group server {
	target live path="./live" type=server
}
use modrinth spark
"#;

const MODS: usize = 2;
const SODIUM: usize = 3;
const IRIS: usize = 4;
const GROUP: usize = 5;
const LIVE: usize = 6;
const SPARK: usize = 7;

fn app() -> App {
    app_of(PACK, "mcman.kdl".as_ref())
}

fn on_row(app: &mut App, row: usize) {
    press(app, &[KeyCode::Home]);
    press(app, &vec![KeyCode::Down; row]);
}

fn with_modifier(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
    app.on_key(KeyEvent::new(code, modifiers));
}

fn alt(app: &mut App, code: KeyCode) {
    with_modifier(app, code, KeyModifiers::ALT);
}

fn footer(app: &mut App) -> String {
    let screen = render(app, (120, 24));
    let line = screen.lines().last().unwrap_or_default();
    let words: Vec<&str> = line.split_whitespace().collect();

    words.join(" ")
}

#[test]
fn the_footer_says_what_works_on_the_row() {
    let mut app = app();
    on_row(&mut app, GROUP);
    assert_eq!(
        footer(&mut app),
        "enter fold e edit a add del remove ? keys"
    );

    on_row(&mut app, SODIUM);
    assert_eq!(footer(&mut app), "enter open a add del remove ? keys");

    keys(&mut app, "d");
    assert!(footer(&mut app).contains("ctrl+s save"));
}

#[test]
fn enter_folds_what_holds_rows_and_e_opens_it() {
    let mut app = app();
    on_row(&mut app, MODS);
    press(&mut app, &[KeyCode::Enter]);
    assert!(matches!(app.page(), Page::Tree));
    assert!(!render(&mut app, SIZE).contains("sodium"));
    press(&mut app, &[KeyCode::Enter]);
    assert!(render(&mut app, SIZE).contains("sodium"));

    keys(&mut app, "e");
    assert!(matches!(app.page(), Page::Entry(_)));

    press(&mut app, &[KeyCode::Esc]);
    on_row(&mut app, LIVE);
    press(&mut app, &[KeyCode::Enter]);
    assert!(matches!(app.page(), Page::Entry(_)));
}

#[test]
fn alt_and_an_arrow_move_the_row_past_its_neighbour() {
    let mut app = app();
    on_row(&mut app, IRIS);
    alt(&mut app, KeyCode::Up);
    let text = changed_text(&app);
    assert!(
        text.contains("use modrinth iris\n\tuse modrinth sodium"),
        "{text}"
    );

    alt(&mut app, KeyCode::Down);
    assert!(app.document().changes().is_empty());
}

#[test]
fn moving_past_the_edge_leaves_the_folder() {
    let mut app = app();
    on_row(&mut app, SODIUM);
    alt(&mut app, KeyCode::Up);

    let text = changed_text(&app);
    assert!(text.contains("use modrinth sodium\ndir mods {"), "{text}");
}

#[test]
fn moving_into_an_open_folder_goes_inside_it() {
    let mut app = app();
    on_row(&mut app, SPARK);
    alt(&mut app, KeyCode::Up);

    let text = changed_text(&app);
    assert!(
        text.contains("type=server\n\tuse modrinth spark\n}"),
        "{text}"
    );
}

#[test]
fn a_group_is_added_as_a_draft_and_kept_with_add() {
    let mut app = app();
    on_row(&mut app, GROUP);
    keys(&mut app, "a");
    assert!(matches!(app.page(), Page::AddMenu(_)));
    let screen = render(&mut app, SIZE);
    for wanted in ["addon", "folder", "group", "target", "platform"] {
        assert!(screen.contains(wanted), "{wanted}: {screen}");
    }
    press(&mut app, &[KeyCode::Down, KeyCode::Down, KeyCode::Enter]);
    assert!(matches!(app.page(), Page::Entry(_)));
    assert!(render(&mut app, SIZE).contains("Add"));

    press(&mut app, &[KeyCode::End, KeyCode::Enter]);

    assert!(matches!(app.page(), Page::Tree));
    let text = changed_text(&app);
    assert!(text.contains("group group {"), "{text}");
}

#[test]
fn a_draft_that_is_left_is_not_added() {
    let mut app = app();
    on_row(&mut app, GROUP);
    keys(&mut app, "a");
    press(&mut app, &[KeyCode::Down, KeyCode::Down, KeyCode::Enter]);
    press(&mut app, &[KeyCode::Esc, KeyCode::Esc]);

    assert!(matches!(app.page(), Page::Tree));
    assert!(app.document().changes().is_empty());
}

#[test]
fn a_new_target_has_a_name_and_a_folder_to_build_into() {
    let mut app = app();
    on_row(&mut app, GROUP);
    keys(&mut app, "a");
    press(&mut app, &[KeyCode::Down; 3]);
    press(&mut app, &[KeyCode::Enter, KeyCode::End, KeyCode::Enter]);

    let text = changed_text(&app);
    assert!(
        text.contains("target client path=\"./build/client\" type=client"),
        "{text}"
    );
}

#[test]
fn addon_is_first_on_a_mod_and_enter_goes_to_the_search() {
    let mut app = app();
    on_row(&mut app, SODIUM);
    keys(&mut app, "a");
    press(&mut app, &[KeyCode::Enter]);

    assert!(matches!(app.page(), Page::Add(_)));
}

fn planned(app: &mut App) -> bool {
    app.take_commands(later())
        .iter()
        .any(|command| matches!(command, Command::PlanSave { .. }))
}

#[test]
fn ctrl_s_saves_from_a_page() {
    let mut app = app();
    on_row(&mut app, SODIUM);
    keys(&mut app, "d");
    keys(&mut app, "e");
    with_modifier(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);

    assert!(matches!(app.page(), Page::Tree));
    assert!(planned(&mut app));
}

#[test]
fn saving_at_the_quit_question_quits_when_it_is_saved() {
    let mut app = app();
    on_row(&mut app, SODIUM);
    keys(&mut app, "dqs");

    assert!(planned(&mut app));
    assert!(!app.has_quit());
    app.on_reply(plan("a\n", "b\n"));
    with_modifier(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    app.on_reply(Reply::Saved(Ok(OpenPack {
        file: PackFile::Manifest("mcman.kdl".into()),
        document: parsed(PACK),
        locked: LockedVersions::default(),
    })));

    assert!(app.has_quit());
}

#[test]
fn leaving_the_quit_question_keeps_the_app_open() {
    let mut app = app();
    on_row(&mut app, SODIUM);
    keys(&mut app, "dq");
    press(&mut app, &[KeyCode::Esc]);

    assert!(!app.is_asking_to_quit() && !app.has_quit());
    assert!(!app.document().changes().is_empty());
}

#[test]
fn a_reply_that_fails_to_save_does_not_quit() {
    let mut app = app();
    on_row(&mut app, SODIUM);
    keys(&mut app, "dqs");
    app.on_reply(Reply::SavePlanned(Err("no disk".into())));

    assert!(!app.has_quit());
    assert!(render(&mut app, SIZE).contains("no disk"));
}

#[test]
fn a_draft_is_not_shown_as_unsaved() {
    let mut app = app();
    on_row(&mut app, GROUP);
    keys(&mut app, "a");
    press(&mut app, &[KeyCode::Down, KeyCode::Down, KeyCode::Enter]);

    keys(&mut app, "w");
    assert!(!planned(&mut app));
    with_modifier(&mut app, KeyCode::Char('c'), KeyModifiers::CONTROL);
    assert!(app.has_quit());
}

#[test]
fn a_target_page_lists_what_it_gets_and_where_from() {
    let mut app = app();
    on_row(&mut app, LIVE);
    press(&mut app, &[KeyCode::Enter]);
    let page = render(&mut app, SIZE);
    assert!(page.contains("3 addons"), "{page}");

    press(&mut app, &[KeyCode::End, KeyCode::Up, KeyCode::Enter]);
    let screen = render(&mut app, SIZE);
    for wanted in ["sodium", "iris", "spark", "mods/"] {
        assert!(screen.contains(wanted), "{wanted}: {screen}");
    }

    press(&mut app, &[KeyCode::Enter]);
    assert!(matches!(app.page(), Page::Entry(_)));
}
