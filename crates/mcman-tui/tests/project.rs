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
    press(&mut app, &[KeyCode::Enter]);
    answer_project(&mut app, project_page());

    app
}

fn has_add_button(screen: &str) -> bool {
    screen.lines().skip(1).any(|line| line.contains("➕ add"))
}

fn on_a_result() -> App {
    let mut app = manifest_app();
    keys(&mut app, "ax");
    answer_search(&mut app, vec![hit("appleskin")]);
    press(&mut app, &[KeyCode::Enter]);
    let mut page = project_page();
    page.id = "appleskin".into();
    page.slug = "appleskin".into();
    page.title = "AppleSkin".into();
    answer_project(&mut app, page);

    app
}

#[test]
fn the_page_is_there_at_every_size_without_tags() {
    let mut app = on_create();

    for size in SIZES {
        let screen = render(&mut app, size);
        for part in ["Create", "About", "Versions 2"] {
            assert!(screen.contains(part), "lacks {part} at {size:?}:\n{screen}");
        }
        assert!(!screen.contains('<') && !screen.contains("**"), "{screen}");
    }
}

#[test]
fn a_result_is_read_and_then_added() {
    let mut app = on_a_result();
    let screen = render(&mut app, SIZE);
    assert!(has_add_button(&screen), "{screen}");
    assert!(screen.contains("a picture"), "{screen}");

    keys(&mut app, "a");
    assert!(matches!(app.page(), Page::Confirm(_)));
    answer_plan(&mut app, Ok(addition()));
    press(&mut app, &[KeyCode::Enter]);

    assert!(matches!(app.page(), Page::Project(_)));
    assert!(changed_text(&app).contains("modrinth appleskin"));
    let screen = render(&mut app, SIZE);
    assert!(!has_add_button(&screen), "{screen}");
    assert!(screen.contains("d remove"), "{screen}");
}

#[test]
fn a_picked_version_is_the_version_added() {
    let mut app = on_a_result();
    render(&mut app, SIZE);
    click(&mut app, SIZE, "Versions 2");
    press(&mut app, &[KeyCode::Down]);
    assert!(render(&mut app, SIZE).contains("older"));

    press(&mut app, &[KeyCode::Enter]);
    let request = answer_plan(&mut app, Ok(addition()));
    let written = format!("{:?}", request.candidate);
    assert!(written.contains("6.0.10"), "{written}");
}

#[test]
fn removing_from_the_page_keeps_the_page() {
    let mut app = on_create();
    keys(&mut app, "d");

    assert!(matches!(app.page(), Page::Project(_)));
    assert!(!changed_text(&app).contains("modrinth create\n"));
    assert!(render(&mut app, SIZE).contains("➕ add"));
}

#[test]
fn a_dependency_opens_its_own_page() {
    let mut app = on_create();
    render(&mut app, SIZE);
    click(&mut app, SIZE, "Dependencies");
    let screen = render(&mut app, SIZE);
    assert!(
        screen.contains("Flywheel  required") && screen.contains("needs this"),
        "{screen}"
    );

    press(&mut app, &[KeyCode::Home, KeyCode::Enter]);
    let asked = app.take_commands(later());
    assert!(asked.iter().any(
        |command| matches!(command, Command::ProjectPage(request) if request.project == "flywheel")
    ));
    press(&mut app, &[KeyCode::Esc]);
    assert!(render(&mut app, SIZE).contains("needs this"));
}

#[test]
fn a_link_and_the_o_key_ask_for_the_browser() {
    let mut app = on_create();
    keys(&mut app, "o");
    assert_eq!(
        app.take_url_request().as_deref(),
        Some("https://modrinth.com/mod/create")
    );

    render(&mut app, SIZE);
    click(&mut app, SIZE, "page");
    assert!(app.take_url_request().is_some());
}

#[test]
fn a_page_that_cannot_load_says_why() {
    let mut app = manifest_app();
    keys(&mut app, "j");
    press(&mut app, &[KeyCode::Enter]);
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
    assert!(matches!(app.page(), Page::Tree));
}

#[test]
fn pictures_are_asked_for_and_the_text_does_not_wait_forever() {
    let mut app = manifest_app().with_painter(Some(Painter::half_blocks((0, 0, 0))));
    keys(&mut app, "j");
    press(&mut app, &[KeyCode::Enter]);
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
