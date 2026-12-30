mod common;

use common::*;
use mcman_editing::{lock::LockedVersions, open::OpenPack, source_kind::SourceKind};
use mcman_ops::convert::pack_file::PackFile;
use mcman_tui::{App, ManifestCommand, Page, Reply, SaveCommand, WorkerRequest};
use ratatui::{
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
    style::Modifier,
};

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

const MODS: usize = 3;
const SODIUM: usize = 4;
const IRIS: usize = 5;
const GROUP: usize = 6;
const LIVE: usize = 7;
const SPARK: usize = 8;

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
    assert_eq!(footer(&mut app), "enter fold edit add delete ? keys");

    on_row(&mut app, SODIUM);
    assert_eq!(footer(&mut app), "→ edit add delete ? keys");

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
fn addon_is_first_on_a_mod_and_enter_goes_to_the_search() {
    let mut app = app();
    on_row(&mut app, SODIUM);
    keys(&mut app, "aa");
    press(&mut app, &[KeyCode::Enter]);

    let Page::Add(add) = app.page() else {
        panic!("not adding")
    };
    assert_eq!(add.source(), SourceKind::Modrinth);
}

fn planned(app: &mut App) -> bool {
    app.take_commands(later())
        .iter()
        .any(|command| matches!(command, WorkerRequest::Save(SaveCommand::Plan { .. })))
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
fn a_target_page_lists_what_it_gets_and_opens_each() {
    let mut app = app();
    on_row(&mut app, LIVE);
    press(&mut app, &[KeyCode::Enter]);
    let page = render(&mut app, SIZE);
    for wanted in ["3 addons", "sodium", "iris", "spark"] {
        assert!(page.contains(wanted), "{wanted}: {page}");
    }

    press(&mut app, &[KeyCode::End, KeyCode::Enter]);
    let opened = render(&mut app, SIZE);
    assert!(
        opened.contains("spark") && !opened.contains("3 addons"),
        "{opened}"
    );

    press(&mut app, &[KeyCode::Esc]);
    assert!(render(&mut app, SIZE).contains("3 addons"));
}

#[test]
fn the_buttons_of_a_page_are_one_line_to_the_arrows() {
    let mut app = app();
    on_row(&mut app, LIVE);
    press(&mut app, &[KeyCode::Enter]);

    press(&mut app, &[KeyCode::Down; 3]);
    press(&mut app, &[KeyCode::Right, KeyCode::Right, KeyCode::Right]);
    assert!(app.document().changes().is_empty(), "right removes nothing");
    press(&mut app, &[KeyCode::Down]);
    press(&mut app, &[KeyCode::Enter]);
    assert!(!render(&mut app, SIZE).contains("3 addons"));
    press(&mut app, &[KeyCode::Esc]);

    press(&mut app, &[KeyCode::Up, KeyCode::Right, KeyCode::Enter]);
    assert!(matches!(app.page(), Page::Destination { .. }));
    press(&mut app, &[KeyCode::Esc, KeyCode::Left]);
    assert!(matches!(app.page(), Page::Entry(_)));
    press(&mut app, &[KeyCode::Left]);
    assert!(matches!(app.page(), Page::Tree));
}

#[test]
fn a_long_list_scrolls_with_its_page() {
    let addons: String = (0..60)
        .map(|n| format!("use modrinth mod{n:02}\n"))
        .collect();
    let manifest = format!(
        "platform minecraft version=\"1.21.1\"\ntarget live path=\"./live\" type=server\n{addons}"
    );
    let mut app = app_of(&manifest, "mcman.kdl".as_ref());
    press(&mut app, &[KeyCode::Home, KeyCode::Down, KeyCode::Down]);
    keys(&mut app, "e");
    let top = render(&mut app, SIZE);
    assert!(top.contains("60 addons") && !top.contains("mod59"), "{top}");

    press(&mut app, &[KeyCode::End]);
    let bottom = render(&mut app, SIZE);
    assert!(
        bottom.contains("mod59") && !bottom.contains("60 addons"),
        "{bottom}"
    );

    press(&mut app, &[KeyCode::Home]);
    assert!(render(&mut app, SIZE).contains("name"));
}

#[test]
fn a_long_name_in_a_list_is_wrapped() {
    let name = "a-mod-whose-name-goes-on-and-on-until-it-does-not-fit";
    let manifest = format!(
        "platform minecraft version=\"1.21.1\"\ntarget live path=\"./live\" type=server\nuse modrinth {name}\n"
    );
    let mut app = app_of(&manifest, "mcman.kdl".as_ref());
    press(&mut app, &[KeyCode::Home, KeyCode::Down, KeyCode::Down]);
    keys(&mut app, "e");

    let screen = render(&mut app, (40, 24));

    assert!(screen.contains("a-mod-whose-name"), "{screen}");
    assert!(screen.contains("does-not-fit"), "{screen}");
}

#[test]
fn a_version_stays_beside_the_first_line_of_a_long_name() {
    let manifest = "platform minecraft version=\"1.21.1\"\ntarget live path=\"./live\" type=server\nuse modrinth a-mod-whose-name-goes-on-and-on version=\"4.5.6\"\n";
    let mut app = app_of(manifest, "mcman.kdl".as_ref());
    press(&mut app, &[KeyCode::Home, KeyCode::Down, KeyCode::Down]);
    keys(&mut app, "e");

    let screen = render(&mut app, (40, 24));

    let first = screen
        .lines()
        .find(|row| row.contains("a-mod-whose"))
        .expect("the addon is listed");
    assert!(first.contains("4.5.6"), "{screen}");
    assert!(!first.contains("and-on"), "{screen}");
}

#[test]
fn a_long_path_is_broken_after_a_slash() {
    let manifest =
        "platform minecraft version=\"1.21.1\"\nuse file \"build/libs/a-long-datapack-name.zip\"\n";
    let mut app = app_of(manifest, "mcman.kdl".as_ref());
    press(&mut app, &[KeyCode::Home, KeyCode::Down, KeyCode::Down]);
    keys(&mut app, "e");

    let screen = render(&mut app, (34, 30));

    assert!(screen.contains("a-long-datapack-name.zip"), "{screen}");
}

fn underlined_in(app: &mut App, word: &str) -> String {
    let (column, row) = place_of(app, SIZE, word);
    let buffer = drawn(app, SIZE);

    (column..)
        .zip(word.chars())
        .filter(|(x, _)| buffer[(*x, row)].modifier.contains(Modifier::UNDERLINED))
        .map(|(_, letter)| letter)
        .collect()
}

#[test]
fn buttons_hints_and_menus_underline_the_letter_that_presses_them() {
    let mut app = app();
    on_row(&mut app, LIVE);
    press(&mut app, &[KeyCode::Enter]);

    for (word, letter) in [
        ("Build", "B"),
        ("Move", "M"),
        ("Delete", "D"),
        ("build", "b"),
        ("delete", "d"),
    ] {
        assert_eq!(underlined_in(&mut app, word), letter, "{word}");
    }

    press(&mut app, &[KeyCode::Esc, KeyCode::Home]);
    keys(&mut app, "a");
    for (word, letter) in [("addon", "a"), ("folder", "f"), ("include", "i")] {
        assert_eq!(underlined_in(&mut app, word), letter, "{word}");
    }
}

#[test]
fn a_field_is_underlined_from_side_to_side() {
    let mut app = app();
    on_row(&mut app, LIVE);
    press(&mut app, &[KeyCode::Enter]);
    let (column, row) = place_of(&mut app, SIZE, "./live");
    let buffer = drawn(&mut app, SIZE);
    let is_underlined = |x: u16| buffer[(x, row)].modifier.contains(Modifier::UNDERLINED);

    assert!(is_underlined(column - 1) && is_underlined(column + 8));
    assert!(!is_underlined(column - 2));
}

#[test]
fn u_on_the_pack_updates_everything_with_something_newer() {
    for typed in ["u", "eu"] {
        let manifest = "dir mods {\n\tuse modrinth create-aeronautics version=\"1.2.0\"\n}\n";
        let mut app = app_of(manifest, "mcman.kdl".as_ref());
        looked_up(&mut app);
        press(&mut app, &[KeyCode::Home]);

        keys(&mut app, typed);

        let changed = changed_text(&app);
        assert!(
            changed.contains("create-aeronautics version=\"1.3.0\""),
            "{typed}: {changed}"
        );
    }
}

fn saved(app: &mut App) {
    app.on_reply(Reply::Saved(Ok(OpenPack {
        file: PackFile::Manifest("mcman.kdl".into()),
        document: parsed(PACK),
        locked: LockedVersions::default(),
    })));
}

#[test]
fn a_save_that_is_dropped_does_not_build_after_a_later_one() {
    let mut app = app();
    on_row(&mut app, SODIUM);
    keys(&mut app, "d");
    on_row(&mut app, LIVE - 1);
    keys(&mut app, "b?");
    app.on_reply(plan("a\n", "b\n"));
    press(&mut app, &[KeyCode::Esc]);
    keys(&mut app, "w");
    app.on_reply(plan("a\n", "b\n"));
    keys(&mut app, "y");
    app.take_commands(later());
    saved(&mut app);

    let asked = app.take_commands(later());
    assert!(!asked.iter().any(|command| matches!(
        command,
        WorkerRequest::Manifest(ManifestCommand::Build { .. })
    )));
}

#[test]
fn saving_at_the_quit_question_while_adding_does_not_quit_after_a_later_save() {
    let mut app = app();
    on_row(&mut app, SODIUM);
    keys(&mut app, "d");
    app.take_commands(later());
    search(&mut app, "x");
    answer_search(&mut app, vec![hit("appleskin")]);
    with_modifier(&mut app, KeyCode::Enter, KeyModifiers::ALT);
    with_modifier(&mut app, KeyCode::Char('c'), KeyModifiers::CONTROL);
    keys(&mut app, "s");
    answer_plan(&mut app, Ok(addition()));
    press(&mut app, &[KeyCode::Esc]);
    keys(&mut app, "w");
    app.on_reply(plan("a\n", "b\n"));
    keys(&mut app, "y");
    saved(&mut app);

    assert!(!app.has_quit());
}

#[test]
fn a_double_click_under_the_quit_question_opens_nothing() {
    let mut app = app();
    on_row(&mut app, SODIUM);
    keys(&mut app, "dq");
    click(&mut app, SIZE, "iris");
    click(&mut app, SIZE, "iris");

    assert!(app.is_asking_to_quit());
    assert!(matches!(app.page(), Page::Tree));
}

#[test]
fn a_tall_problem_scrolled_into_keeps_its_last_rows_on_screen() {
    let manifest = "platform minecraft version=\"1.21.1\"\nuse modrinth create \"one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen ENDOFIT\"=1\n";
    let mut app = app_of(manifest, "mcman.kdl".as_ref());
    keys(&mut app, "j");
    press(&mut app, &[KeyCode::Enter]);
    press(&mut app, &[KeyCode::Down; 30]);
    let tall = (60, 60);
    let above_the_link =
        place_of(&mut app, tall, "Modrinth").1 - place_of(&mut app, tall, "ENDOFIT").1;

    for height in 8..30 {
        let screen = render(&mut app, (60, height));
        let Some(link) = screen.lines().position(|line| line.contains("Modrinth")) else {
            continue;
        };
        let Some(wanted) = link
            .checked_sub(usize::from(above_the_link))
            .filter(|row| *row >= 2)
        else {
            continue;
        };

        assert!(
            screen
                .lines()
                .nth(wanted)
                .is_some_and(|line| line.contains("ENDOFIT")),
            "{height}: {screen}"
        );
    }
}
