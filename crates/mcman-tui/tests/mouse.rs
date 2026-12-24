mod common;

use std::time::{Duration, Instant};

use common::*;
use mcman_tui::{App, Browsing, Page, VersionStyle};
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
    assert!(matches!(app.page(), Page::Tree));

    click_at(&mut app, place, start + Duration::from_millis(1100));
    assert!(matches!(app.page(), Page::Entry(_)));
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
    click(&mut app, SIZE, "add");
    assert!(matches!(app.page(), Page::AddMenu(_)));

    let mut app = manifest_app();
    click(&mut app, SIZE, "? keys");
    assert!(matches!(app.page(), Page::Help { .. }));
}

#[test]
fn source_tabs_are_clickable_where_there_is_no_menu_to_go_back_to() {
    let mut app = App::browsing(Browsing::default());
    app.search_or_open("");
    render(&mut app, SIZE);
    click(&mut app, SIZE, "GitHub");
    let Page::Add(add) = app.page() else {
        panic!("not adding")
    };
    assert_eq!(add.source().name(), "GitHub");
}

#[test]
fn search_results_are_clickable() {
    let mut app = manifest_app();
    search(&mut app, "x");
    answer_search(&mut app, vec![hit("first"), hit("second")]);
    click(&mut app, SIZE, "second");
    assert!(matches!(app.page(), Page::Project(_)));
    keys(&mut app, "a");
    let request = answer_plan(&mut app, Ok(addition()));
    assert_eq!(request.candidate.entry_name(), "second");
    assert!(matches!(app.page(), Page::Confirm(_)));
}

#[test]
fn side_choices_and_settings_values_are_clickable() {
    let mut app = manifest_app();
    click(&mut app, SIZE, "create-aeronautics");
    keys(&mut app, "s");
    click(&mut app, SIZE, "server");
    let text = changed_text(&app);
    assert!(
        text.contains("create-aeronautics meta:side=server"),
        "{text}"
    );

    let mut app = manifest_app();
    keys(&mut app, ",");
    click(&mut app, SIZE, "versions");
    assert_eq!(app.settings().versions, VersionStyle::AsWritten);
    click(&mut app, SIZE, "icons");
    click(&mut app, SIZE, "Plain");
    press(&mut app, &[KeyCode::Esc, KeyCode::Esc]);
    assert!(render(&mut app, SIZE).contains("v dir mods/"));
}

#[test]
fn a_breadcrumb_goes_back_to_its_page() {
    let mut app = manifest_app();
    keys(&mut app, ",");
    press(&mut app, &[KeyCode::Enter]);
    assert!(matches!(app.page(), Page::Choice { .. }));

    click(&mut app, SIZE, "settings");
    assert!(matches!(app.page(), Page::Settings { .. }));
    click(&mut app, SIZE, "neko-pack");
    assert!(matches!(app.page(), Page::Tree));
}

#[test]
fn going_back_by_mouse_never_drops_unsaved_edits() {
    let mut app = manifest_app();
    keys(&mut app, "jda");
    click(&mut app, SIZE, "neko-pack");

    assert!(!app.has_quit());
    assert!(!app.document().changes().is_empty());
    assert!(matches!(app.page(), Page::Tree));
}

#[test]
fn the_quit_question_has_buttons() {
    let mut app = manifest_app();
    keys(&mut app, "jdq");
    click(&mut app, SIZE, "esc cancel");
    assert!(!app.has_quit());

    keys(&mut app, "q");
    click(&mut app, SIZE, "don't save");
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
