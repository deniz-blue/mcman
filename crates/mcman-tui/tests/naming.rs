mod common;

use common::*;
use mcman_tui::{draw, App, Page};
use ratatui::{
    backend::TestBackend,
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEventKind},
    style::Modifier,
    Terminal,
};

const SIZE: (u16, u16) = (80, 24);
const WIDE: (u16, u16) = (150, 40);

fn adding(row: &str, letter: &str) -> App {
    let mut app = manifest_app();
    click(&mut app, WIDE, row);
    keys(&mut app, "a");
    keys(&mut app, letter);

    app
}

fn enter(app: &mut App) {
    press(app, &[KeyCode::Enter]);
}

fn erase(app: &mut App) {
    press(app, &[KeyCode::Backspace; 30]);
}

#[test]
fn a_folder_is_named_in_the_row_it_lands_in() {
    let mut app = adding("server", "f");
    keys(&mut app, "kube");

    let screen = render(&mut app, WIDE);
    assert!(screen.contains("kubejs/config/"), "{screen}");
    assert!(screen.contains("enter create"), "{screen}");
    assert!(screen.contains("tab complete"), "{screen}");
    assert!(app.document().changes().is_empty() || matches!(app.page(), Page::Naming(_)));

    enter(&mut app);

    assert!(matches!(app.page(), Page::Tree));
    assert!(
        changed_text(&app).contains("\tdir kube {"),
        "{}",
        changed_text(&app)
    );
}

#[test]
fn enter_on_an_empty_folder_name_takes_the_highlighted_suggestion() {
    let mut app = adding("server", "f");

    enter(&mut app);

    assert!(
        changed_text(&app).contains("\tdir mods {\n\t}"),
        "{}",
        changed_text(&app)
    );
}

#[test]
fn a_suggestion_moved_to_is_the_one_created() {
    let mut app = adding("server", "f");
    keys(&mut app, "con");
    press(&mut app, &[KeyCode::Down, KeyCode::Down]);

    enter(&mut app);

    let text = changed_text(&app);
    assert!(text.contains("dir defaultconfigs {"), "{text}");
}

fn highlighted_suggestion(app: &mut App) -> Option<String> {
    let buffer = drawn(app, WIDE);
    let (left, top) = place_of(app, WIDE, "┌");
    let screen = render(app, WIDE);

    (top + 1..buffer.area.height)
        .take_while(|row| buffer[(left, *row)].symbol() == "│")
        .find(|row| {
            buffer[(left + 1, *row)]
                .modifier
                .contains(Modifier::REVERSED)
        })
        .and_then(|row| screen.lines().nth(usize::from(row)).map(str::to_owned))
}

#[test]
fn nothing_is_highlighted_once_something_is_typed_until_it_is_moved_to() {
    let mut app = adding("server", "f");
    assert!(highlighted_suggestion(&mut app).is_some());

    keys(&mut app, "con");
    assert_eq!(highlighted_suggestion(&mut app), None);

    press(&mut app, &[KeyCode::Down]);
    let highlighted = highlighted_suggestion(&mut app).unwrap();
    assert!(highlighted.contains("config/"), "{highlighted}");

    enter(&mut app);
    assert!(
        changed_text(&app).contains("\tdir config {"),
        "{}",
        changed_text(&app)
    );
}

#[test]
fn enter_creates_what_was_typed_while_nothing_is_highlighted() {
    let mut app = adding("server", "f");
    keys(&mut app, "con");

    enter(&mut app);

    assert!(
        changed_text(&app).contains("\tdir con {"),
        "{}",
        changed_text(&app)
    );
}

#[test]
fn up_from_the_typed_name_goes_to_the_last_suggestion() {
    let mut app = adding("server", "f");
    keys(&mut app, "con");
    press(&mut app, &[KeyCode::Up]);

    enter(&mut app);

    assert!(
        changed_text(&app).contains("dir \"kubejs/config\""),
        "{}",
        changed_text(&app)
    );
}

#[test]
fn tab_completes_the_folder_name() {
    let mut app = adding("server", "f");
    keys(&mut app, "resou");
    press(&mut app, &[KeyCode::Tab]);
    keys(&mut app, "-extra");

    enter(&mut app);

    let text = changed_text(&app);
    assert!(text.contains("dir resourcepacks-extra"), "{text}");
}

#[test]
fn a_click_on_a_suggestion_creates_it() {
    let mut app = adding("server", "f");

    click(&mut app, WIDE, "mod settings");

    assert!(matches!(app.page(), Page::Tree));
    assert!(
        changed_text(&app).contains("\tdir config {"),
        "{}",
        changed_text(&app)
    );
}

#[test]
fn one_undo_takes_the_whole_addition_back() {
    let mut app = adding("server", "t");
    press(&mut app, &[KeyCode::Down, KeyCode::Enter]);
    erase(&mut app);
    keys(&mut app, "dedicated");
    enter(&mut app);
    assert!(changed_text(&app).contains("target dedicated"));

    undo(&mut app);

    assert!(app.document().changes().is_empty());
}

#[test]
fn esc_leaves_nothing_behind() {
    for letter in ["f", "g"] {
        let mut app = adding("server", letter);
        keys(&mut app, "abc");

        press(&mut app, &[KeyCode::Esc]);

        assert!(matches!(app.page(), Page::Tree));
        assert!(app.document().changes().is_empty());
    }
}

#[test]
fn a_click_beside_the_name_cancels_and_one_on_it_does_not() {
    let mut app = adding("server", "g");
    keys(&mut app, "zzz");

    click(&mut app, WIDE, "zzz");
    assert!(matches!(app.page(), Page::Naming(_)));

    click(&mut app, WIDE, "neoforge");
    assert!(matches!(app.page(), Page::Tree));
    assert!(app.document().changes().is_empty());
}

#[test]
fn the_wheel_does_not_cancel_a_name() {
    let mut app = adding("server", "g");

    mouse(&mut app, MouseEventKind::ScrollDown, (4, 4), later());

    assert!(matches!(app.page(), Page::Naming(_)));
}

#[test]
fn a_row_being_named_is_not_unsaved_yet() {
    let mut app = adding("server", "g");

    app.on_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));

    assert!(app.has_quit());
}

#[test]
fn a_group_left_unnamed_is_called_group() {
    let mut app = adding("server", "g");
    assert!(render(&mut app, WIDE).contains("group"));

    enter(&mut app);

    assert!(matches!(app.page(), Page::Tree));
    assert!(changed_text(&app).contains("group group {"));
}

#[test]
fn a_new_target_has_its_type_picked_and_a_folder_to_build_into() {
    let mut app = adding("server", "t");
    let screen = render(&mut app, WIDE);
    for wanted in ["files", "client", "packwiz", "mrpack", "unsup"] {
        assert!(screen.contains(wanted), "{wanted}: {screen}");
    }

    enter(&mut app);
    assert!(matches!(app.page(), Page::Naming(_)));
    enter(&mut app);

    let text = changed_text(&app);
    assert!(
        text.contains("target client path=\"./build/client\" type=client"),
        "{text}"
    );
}

#[test]
fn a_target_renamed_as_it_is_made_builds_into_its_name() {
    let mut app = adding("server", "t");
    enter(&mut app);
    keys(&mut app, "-dev");

    enter(&mut app);

    let text = changed_text(&app);
    assert!(
        text.contains("target client-dev path=\"./build/client-dev\" type=client"),
        "{text}"
    );
}

#[test]
fn a_name_the_file_cannot_hold_is_refused_and_kept_open() {
    let mut app = adding("server", "t");
    enter(&mut app);
    keys(&mut app, " two words");

    enter(&mut app);

    assert!(matches!(app.page(), Page::Naming(_)));
    assert!(render(&mut app, WIDE).contains("must start with"));
}

#[test]
fn a_platform_is_made_without_a_version() {
    let mut app = adding("server", "p");
    let screen = render(&mut app, WIDE);
    assert!(screen.contains("paper"), "{screen}");

    click(&mut app, WIDE, "paper");

    assert!(matches!(app.page(), Page::Tree));
    assert!(
        changed_text(&app).contains("\tplatform paper\n"),
        "{}",
        changed_text(&app)
    );
}

#[test]
fn a_platform_the_pack_has_is_not_offered_again() {
    let mut app = manifest_app();
    press(&mut app, &[KeyCode::Home]);
    keys(&mut app, "a");
    keys(&mut app, "p");

    let screen = render(&mut app, SIZE);

    let offered: String = screen
        .lines()
        .filter_map(|line| line.split('│').nth(1))
        .collect();
    assert!(offered.contains("fabric"), "{screen}");
    assert!(!offered.contains("neoforge"), "{screen}");
    assert!(!offered.contains("minecraft"), "{screen}");
}

#[test]
fn an_include_asks_for_its_format_and_then_where_it_is() {
    let mut app = adding("server", "i");
    press(&mut app, &[KeyCode::Enter]);
    let screen = render(&mut app, WIDE);
    assert!(screen.contains("path or URL"), "{screen}");

    enter(&mut app);
    assert!(matches!(app.page(), Page::Naming(_)));

    app.on_paste("https://example.com/pack.toml");
    enter(&mut app);

    assert!(matches!(app.page(), Page::Tree));
    let text = changed_text(&app);
    assert!(
        text.contains("include packwiz \"https://example.com/pack.toml\""),
        "{text}"
    );
}

#[test]
fn the_row_being_named_fits_a_narrow_window() {
    for size in [SIZE, (50, 20)] {
        let mut app = adding("server", "f");
        keys(&mut app, "res");

        let screen = render(&mut app, size);

        assert!(screen.contains("resourcepacks/"), "{screen}");
        assert!(screen.contains("res"), "{screen}");
    }
}

#[test]
fn nothing_is_saved_while_a_name_is_being_typed() {
    let mut app = adding("server", "g");

    app.on_key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));

    assert!(matches!(app.page(), Page::Naming(_)));
}

#[test]
fn erasing_the_whole_name_takes_the_one_offered() {
    let mut app = adding("server", "t");
    enter(&mut app);
    erase(&mut app);

    enter(&mut app);

    assert!(changed_text(&app).contains("target client path"));
}

#[test]
fn the_cursor_stands_after_the_typed_name() {
    for size in [SIZE, WIDE] {
        let mut app = adding("server", "g");
        keys(&mut app, "abc");
        let (column, row) = place_of(&mut app, size, "abc");
        let mut terminal = Terminal::new(TestBackend::new(size.0, size.1)).unwrap();

        terminal.draw(|frame| draw(frame, &mut app)).unwrap();

        let cursor = terminal.get_cursor_position().unwrap();
        assert_eq!((cursor.x, cursor.y), (column + 3, row));
    }
}
