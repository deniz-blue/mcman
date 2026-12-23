mod common;

use std::time::Duration;

use common::*;
use mcman_tui::{App, Command, Page, Painter, Reply};
use ratatui::crossterm::event::KeyCode;

const SIZE: (u16, u16) = (100, 32);

fn on_create() -> App {
    let mut app = manifest_app();
    looked_up(&mut app);
    keys(&mut app, "j");
    open_mod_page(&mut app);
    answer_project(&mut app, project_page());

    app
}

fn result_page() -> App {
    let mut app = manifest_app();
    keys(&mut app, "ax");
    answer_search(&mut app, vec![hit("appleskin")]);
    press(&mut app, &[KeyCode::Enter]);

    app
}

fn on_a_result() -> App {
    let mut app = result_page();
    let mut page = project_page();
    page.id = "appleskin".into();
    page.slug = "appleskin".into();
    page.title = "AppleSkin".into();
    answer_project(&mut app, page);

    app
}

fn has_row(screen: &str, name: &str) -> bool {
    screen
        .lines()
        .any(|line| line.split_whitespace().next() == Some(name))
}

#[test]
fn the_page_is_there_at_every_size_without_tags() {
    let mut app = on_create();

    for size in SIZES {
        let screen = render(&mut app, size);
        for part in ["Create", "Aesthetic technology", "About"] {
            assert!(screen.contains(part), "lacks {part} at {size:?}:\n{screen}");
        }
        assert!(has_row(&screen, "Versions"), "{screen}");
        assert!(!screen.contains('<') && !screen.contains("**"), "{screen}");
    }
}

#[test]
fn a_mod_in_the_pack_is_only_read() {
    let mut app = on_create();
    let screen = render(&mut app, SIZE);

    for row in ["Versions", "Links"] {
        assert!(has_row(&screen, row), "{screen}");
    }
    for row in ["Add", "Remove", "Side", "Gallery"] {
        assert!(!has_row(&screen, row), "{screen}");
    }
    keys(&mut app, "ds");
    assert!(matches!(app.page(), Page::Project(_)));
    assert!(app.document().changes().is_empty());
}

#[test]
fn the_facts_end_the_page_and_the_whole_page_scrolls() {
    let mut app = manifest_app();
    keys(&mut app, "j");
    open_mod_page(&mut app);
    let mut page = project_page();
    page.body = "a paragraph\n\n".repeat(30);
    answer_project(&mut app, page);
    let top = render(&mut app, (80, 24));
    assert!(top.contains("Aesthetic technology"), "{top}");
    assert!(!top.contains("Create Mod License"), "{top}");

    for _ in 0..6 {
        press(&mut app, &[KeyCode::PageDown]);
        render(&mut app, (80, 24));
    }
    let end = render(&mut app, (80, 24));
    assert!(!end.contains("Aesthetic technology"), "{end}");
    assert!(end.contains("Create Mod License"), "{end}");

    press(&mut app, &[KeyCode::Home]);
    assert!(render(&mut app, (80, 24)).contains("Aesthetic technology"));
}

#[test]
fn a_result_is_read_and_then_added() {
    let mut app = on_a_result();
    let screen = render(&mut app, SIZE);
    assert!(has_row(&screen, "Add"), "{screen}");
    assert!(!screen.contains("enter add"), "{screen}");
    assert!(screen.contains("a picture"), "{screen}");

    press(&mut app, &[KeyCode::Enter]);
    assert!(matches!(app.page(), Page::Confirm(_)));
    answer_plan(&mut app, Ok(addition()));
    press(&mut app, &[KeyCode::Enter]);

    assert!(matches!(app.page(), Page::Project(_)));
    assert!(changed_text(&app).contains("modrinth appleskin"));
    let screen = render(&mut app, SIZE);
    assert!(!has_row(&screen, "Add"), "{screen}");
}

#[test]
fn a_adds_from_anywhere_on_the_page() {
    let mut app = on_a_result();
    press(&mut app, &[KeyCode::Down, KeyCode::Char('a')]);

    assert!(matches!(app.page(), Page::Confirm(_)));
}

#[test]
fn a_picked_version_is_the_version_added() {
    let mut app = on_a_result();
    render(&mut app, SIZE);
    click(&mut app, SIZE, "Versions");
    let screen = render(&mut app, SIZE);
    assert!(screen.contains("enter add 6.0.11"), "{screen}");
    press(&mut app, &[KeyCode::Down]);
    assert!(render(&mut app, SIZE).contains("older"));

    press(&mut app, &[KeyCode::Enter]);
    let request = answer_plan(&mut app, Ok(addition()));
    let written = format!("{:?}", request.candidate);
    assert!(written.contains("6.0.10"), "{written}");
}

#[test]
fn versions_and_links_are_pages_of_their_own() {
    let mut app = on_create();
    press(&mut app, &[KeyCode::Enter]);
    let screen = render(&mut app, SIZE);
    assert!(screen.contains("› Versions"), "{screen}");
    assert!(screen.contains("fixed a thing"), "{screen}");

    press(&mut app, &[KeyCode::Esc, KeyCode::Down, KeyCode::Enter]);
    let screen = render(&mut app, SIZE);
    assert!(screen.contains("page  modrinth.com/mod/create"), "{screen}");
    press(&mut app, &[KeyCode::Enter]);
    assert!(app.take_url_request().is_some());
    click(&mut app, SIZE, "modrinth.com/mod/create");
    assert!(app.take_url_request().is_some());

    press(&mut app, &[KeyCode::Esc]);
    assert!(has_row(&render(&mut app, SIZE), "Versions"));
}

#[test]
fn the_o_key_asks_for_the_browser() {
    let mut app = on_create();
    keys(&mut app, "o");

    assert_eq!(
        app.take_url_request().as_deref(),
        Some("https://modrinth.com/mod/create")
    );
}

#[test]
fn the_keys_open_from_the_page() {
    let mut app = on_create();
    keys(&mut app, "?");

    assert!(matches!(app.page(), Page::Help { .. }));
}

#[test]
fn a_page_that_cannot_load_says_why() {
    let mut app = manifest_app();
    keys(&mut app, "j");
    open_mod_page(&mut app);
    let request = app
        .take_commands(later())
        .into_iter()
        .find_map(|command| match command {
            Command::ProjectPage(request) => Some(request),
            _ => None,
        })
        .unwrap();
    assert!(render(&mut app, SIZE).contains("⏳"));
    app.on_reply(Reply::ProjectPage(request, Err("no network".into())));

    assert!(render(&mut app, SIZE).contains("no network"));
    press(&mut app, &[KeyCode::Esc]);
    assert!(matches!(app.page(), Page::Addon(_)));
}

#[test]
fn pictures_are_asked_for_and_the_text_does_not_wait_forever() {
    let mut app = manifest_app().with_painter(Some(Painter::half_blocks((0, 0, 0))));
    keys(&mut app, "j");
    open_mod_page(&mut app);
    answer_project(&mut app, project_page());
    assert!(!render(&mut app, SIZE).contains("Welcome"));

    app.take_commands(later() + Duration::from_secs(5));
    let screen = render(&mut app, SIZE);
    assert!(screen.contains("Welcome to Create."), "{screen}");
    render(&mut app, SIZE);
    let smaller = app.take_commands(later());
    assert_eq!(
        smaller.len(),
        1,
        "a late picture gets the space kept for it"
    );
    render(&mut app, SIZE);
    assert!(
        app.take_commands(later()).is_empty(),
        "and is asked for once"
    );
}
