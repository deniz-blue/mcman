mod common;

use common::*;
use mcman_tui::{App, Page};
use ratatui::crossterm::event::KeyCode;

const SIZE: (u16, u16) = (80, 24);
const WIDE: (u16, u16) = (150, 40);

fn menu_on(row: &str, size: (u16, u16)) -> App {
    let mut app = manifest_app();
    click(&mut app, size, row);
    keys(&mut app, "a");

    app
}

fn line_of(screen: &str, wanted: &str) -> usize {
    screen
        .lines()
        .position(|line| line.contains(wanted))
        .unwrap_or_else(|| panic!("no `{wanted}` on screen:\n{screen}"))
}

#[test]
fn the_add_menu_opens_under_the_row_with_the_tree_around_it() {
    for size in [SIZE, WIDE, (50, 20)] {
        let mut app = menu_on("server", size);

        let screen = render(&mut app, size);

        assert_eq!(
            line_of(&screen, "┌"),
            line_of(&screen, "▾ 🧩 server") + 1,
            "{screen}"
        );
        assert!(screen.contains("create-aeronautics"), "{screen}");
        for wanted in ["folder", "group", "target", "platform", "include"] {
            assert!(screen.contains(wanted), "{wanted}: {screen}");
        }
    }
}

#[test]
fn the_add_menu_opens_above_a_row_near_the_bottom() {
    let addons: String = (0..12)
        .map(|number| format!("\tuse modrinth mod-{number}\n"))
        .collect();
    let manifest = format!(
        "platform minecraft version=\"1.21.1\"\ndir mods {{\n{addons}}}\ntarget server path=\"./server\" type=server\n"
    );
    let mut app = app_of(&manifest, "mcman.kdl".as_ref());
    click(&mut app, SIZE, "./server");
    keys(&mut app, "a");

    let screen = render(&mut app, SIZE);

    assert_eq!(
        line_of(&screen, "another modpack") + 3,
        line_of(&screen, "./server"),
        "{screen}"
    );
}

#[test]
fn a_letter_picks_its_kind_at_once() {
    let mut app = menu_on("server", SIZE);

    keys(&mut app, "g");

    assert!(matches!(app.page(), Page::Entry(_)));
    assert!(changed_text(&app).contains("group group {"));
}

#[test]
fn a_click_on_a_line_of_the_add_menu_picks_it() {
    let mut app = menu_on("server", SIZE);

    click(&mut app, SIZE, "its own targets");

    assert!(changed_text(&app).contains("group group {"));
}

#[test]
fn a_click_beside_the_add_menu_only_closes_it() {
    for size in [SIZE, WIDE] {
        let mut app = menu_on("server", size);

        click(&mut app, size, "neoforge");

        assert!(matches!(app.page(), Page::Tree));
        assert!(app.document().changes().is_empty());
    }
}

#[test]
fn esc_closes_the_add_menu() {
    let mut app = menu_on("server", WIDE);

    press(&mut app, &[KeyCode::Esc]);

    assert!(matches!(app.page(), Page::Tree));
}
