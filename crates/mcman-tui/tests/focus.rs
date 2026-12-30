mod common;

use common::*;
use mcman_ops::editing::source_kind::SourceKind;
use mcman_tui::{App, Browsing, Colors, Page};
use ratatui::crossterm::event::KeyCode;

const SIZE: (u16, u16) = (80, 24);

fn colors() -> Colors {
    Colors::on((220, 220, 220), (20, 20, 20))
}

fn grey_rows(app: &mut App) -> Vec<String> {
    let grey = colors().selected.bg.expect("a background");
    let buffer = drawn(app, SIZE);
    let screen = render(app, SIZE);

    screen
        .lines()
        .zip(0..)
        .filter(|(_, y)| (0..SIZE.0).any(|x| buffer[(x, *y)].bg == grey))
        .map(|(line, _)| line.trim().to_owned())
        .collect()
}

fn only_grey_row(app: &mut App) -> String {
    let rows = grey_rows(app);
    assert_eq!(rows.len(), 1, "{rows:?}\n{}", render(app, SIZE));

    rows[0].clone()
}

fn add_page(app: &App) -> (SourceKind, String) {
    let Page::Add(add) = app.page() else {
        panic!("not adding")
    };

    (add.source(), add.input.value().to_owned())
}

fn adding() -> App {
    let mut app = manifest_app().with_colors(colors());
    search(&mut app, "");

    app
}

fn browsing() -> App {
    let mut app = App::browsing(Browsing::default()).with_colors(colors());
    app.search_or_open("");

    app
}

#[test]
fn the_types_are_above_the_input_and_focused_first() {
    let mut app = browsing();
    answer_search(&mut app, vec![hit("create")]);
    let screen = render(&mut app, SIZE);
    let row_of = |wanted: &str| screen.lines().position(|line| line.contains(wanted));

    assert!(row_of("Modrinth").unwrap() < row_of("paste a link").unwrap());
    assert!(only_grey_row(&mut app).contains("Modrinth"), "{screen}");
    assert!(!screen.contains("tab"), "{screen}");
}

#[test]
fn left_and_right_choose_the_type_and_up_and_down_the_row() {
    let mut app = browsing();
    press(&mut app, &[KeyCode::Left, KeyCode::Right]);
    assert_eq!(add_page(&app).0, SourceKind::CurseForge);
    press(&mut app, &[KeyCode::Left]);
    assert_eq!(add_page(&app).0, SourceKind::Modrinth);
    answer_search(&mut app, vec![hit("create"), hit("spark")]);

    press(&mut app, &[KeyCode::Down]);
    assert!(only_grey_row(&mut app).contains("paste a link"));
    press(&mut app, &[KeyCode::Down]);
    assert!(grey_rows(&mut app)[0].contains("create"));
    press(&mut app, &[KeyCode::Down]);
    assert!(grey_rows(&mut app)[0].contains("spark"));
    press(&mut app, &[KeyCode::Up, KeyCode::Up]);
    assert!(only_grey_row(&mut app).contains("paste a link"));
    press(&mut app, &[KeyCode::Up]);
    assert!(only_grey_row(&mut app).contains("Modrinth"));
}

#[test]
fn typing_and_one_enter_open_the_first_result() {
    let mut app = adding();
    keys(&mut app, "create");
    assert_eq!(add_page(&app).1, "create");
    answer_search(&mut app, vec![hit("create")]);
    press(&mut app, &[KeyCode::Enter]);
    assert!(matches!(app.page(), Page::Project(_)));

    let mut app = App::browsing(Browsing::default());
    app.search_or_open("");
    keys(&mut app, "create");
    answer_search(&mut app, vec![hit("create")]);
    press(&mut app, &[KeyCode::Enter]);
    assert!(matches!(app.page(), Page::Project(_)));
}

#[test]
fn arrows_in_the_input_move_the_cursor_and_the_text_stays_between_types() {
    let mut app = browsing();
    keys(&mut app, "ab");
    press(&mut app, &[KeyCode::Left]);
    keys(&mut app, "c");
    assert_eq!(add_page(&app), (SourceKind::Modrinth, "acb".to_owned()));

    press(&mut app, &[KeyCode::Up, KeyCode::Right]);
    assert_eq!(add_page(&app), (SourceKind::CurseForge, "acb".to_owned()));
}

#[test]
fn only_the_focused_row_of_a_project_page_is_grey() {
    let mut app = adding();
    keys(&mut app, "x");
    answer_search(&mut app, vec![hit("appleskin")]);
    press(&mut app, &[KeyCode::Enter]);
    let mut page = project_page();
    page.id = "appleskin".into();
    page.slug = "appleskin".into();
    answer_project(&mut app, page);

    let add_is_filled_as_focused = |app: &mut App| {
        let at = place_of(app, SIZE, "Add ");
        Some(drawn(app, SIZE)[at].bg) == colors().focused_button.bg
    };
    assert!(add_is_filled_as_focused(&mut app));
    assert!(grey_rows(&mut app).is_empty());
    press(&mut app, &[KeyCode::Down]);
    assert!(!add_is_filled_as_focused(&mut app));
    assert!(only_grey_row(&mut app).starts_with("About"));
    press(&mut app, &[KeyCode::Right, KeyCode::Down]);
    assert!(only_grey_row(&mut app).contains("6.0.11"));
}
