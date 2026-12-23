mod common;

use std::time::{Duration, Instant};

use common::*;
use mcman_tui::{Mode, VersionStyle};
use ratatui::crossterm::event::{KeyCode, MouseEventKind};

const SIZE: (u16, u16) = (100, 30);

#[test]
fn a_click_selects_and_the_keys_then_act_on_that_row() {
    let mut app = manifest_app();
    click(&mut app, SIZE, "create-aeronautics");
    keys(&mut app, "d");

    let text = changed_text(&app);
    assert!(!text.contains("create-aeronautics"), "{text}");
    assert!(text.contains("modrinth create version"), "{text}");
}

#[test]
fn a_click_on_the_arrow_or_icon_folds() {
    for wanted in ["▾ 📂 mods/", "📂 mods/"] {
        let mut app = manifest_app();
        click(&mut app, SIZE, wanted);

        let screen = render(&mut app, SIZE);
        assert!(screen.contains("▸ 📁 mods/"), "{screen}");
        assert!(!screen.contains("create-aeronautics"), "{screen}");
    }
}

#[test]
fn a_double_click_opens_details_and_two_slow_ones_do_not() {
    let mut app = manifest_app();
    let place = place_of(&mut app, SIZE, "create-aeronautics");
    let start = Instant::now();

    click_at(&mut app, place, start);
    click_at(&mut app, place, start + Duration::from_secs(1));
    assert!(matches!(app.mode(), Mode::Tree));

    click_at(&mut app, place, start + Duration::from_millis(1100));
    assert!(matches!(app.mode(), Mode::Details(_)));
}

#[test]
fn the_wheel_scrolls_the_tree() {
    let mut app = manifest_app();
    let size = (60, 10);
    assert!(render(&mut app, size).contains("mods/"));

    mouse(&mut app, MouseEventKind::ScrollDown, (5, 5), Instant::now());
    let screen = render(&mut app, size);
    assert!(!screen.contains("▾ 📂 mods/\n      🧩 create "), "{screen}");
    assert!(screen.contains("sodium"), "{screen}");
}

#[test]
fn footer_actions_are_buttons() {
    let mut app = manifest_app();
    click(&mut app, SIZE, "a ➕");
    assert!(matches!(app.mode(), Mode::Add(_)));

    let mut app = manifest_app();
    click(&mut app, SIZE, "? keys");
    assert!(matches!(app.mode(), Mode::Help { .. }));
}

#[test]
fn source_tabs_and_search_results_are_clickable() {
    let mut app = manifest_app();
    keys(&mut app, "ax");
    render(&mut app, SIZE);
    click(&mut app, SIZE, "GitHub");
    let Mode::Add(window) = app.mode() else {
        panic!("no add window")
    };
    assert_eq!(window.source().name(), "GitHub");

    answer_search(&mut app, vec![hit("first"), hit("second")]);
    click(&mut app, SIZE, "second");
    let sent = app.take_commands(Instant::now());
    assert!(sent.iter().any(|command| matches!(
        command,
        mcman_tui::Command::Plan(request) if request.candidate.entry_name() == "second"
    )));
}

#[test]
fn side_choices_and_settings_values_are_clickable() {
    let mut app = manifest_app();
    click(&mut app, SIZE, "create-aeronautics");
    keys(&mut app, "s");
    click(&mut app, SIZE, "📡 server");
    let text = changed_text(&app);
    assert!(
        text.contains("create-aeronautics meta:side=server"),
        "{text}"
    );

    let mut app = manifest_app();
    keys(&mut app, ",");
    click(&mut app, SIZE, "as written");
    assert_eq!(app.settings().versions, VersionStyle::AsWritten);
    click(&mut app, SIZE, "Plain");
    assert!(render(&mut app, SIZE).contains("v mods/"));
}

#[test]
fn a_click_outside_a_window_is_escape() {
    let mut app = manifest_app();
    keys(&mut app, ",");
    render(&mut app, SIZE);
    click_at(&mut app, (0, 0), Instant::now());
    assert!(matches!(app.mode(), Mode::Tree));
}

#[test]
fn clicking_outside_never_drops_unsaved_edits() {
    let mut app = manifest_app();
    keys(&mut app, "jda");
    render(&mut app, SIZE);
    click_at(&mut app, (0, 0), Instant::now());

    assert!(!app.has_quit());
    assert!(!app.document().changes().is_empty());
    assert!(matches!(app.mode(), Mode::Tree));
}

#[test]
fn the_quit_question_has_buttons() {
    let mut app = manifest_app();
    keys(&mut app, "jdq");
    click(&mut app, SIZE, "n back");
    assert!(!app.has_quit());

    keys(&mut app, "q");
    click(&mut app, SIZE, "y 🚪");
    assert!(app.has_quit());
}

#[test]
fn the_row_under_the_pointer_is_highlighted() {
    let mut app = manifest_app();
    let place = place_of(&mut app, SIZE, "sodium");
    mouse(&mut app, MouseEventKind::Moved, place, Instant::now());

    let buffer = drawn(&mut app, SIZE);
    let hovered = buffer[(place.0, place.1)].modifier;
    assert!(
        hovered.contains(ratatui::style::Modifier::UNDERLINED),
        "{hovered:?}"
    );

    press(&mut app, &[KeyCode::Down]);
}
