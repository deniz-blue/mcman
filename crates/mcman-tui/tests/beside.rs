mod common;

use std::time::Duration;

use common::*;
use mcman_ops::editing::{Drill, Found, PageRequest, SourceKind, Then};
use mcman_tui::{App, Command, Page, Reply};
use ratatui::{
    crossterm::event::{KeyCode, MouseEventKind},
    style::Modifier,
};

const WIDE: (u16, u16) = (150, 40);
const NARROW: (u16, u16) = (100, 30);

fn searching_for(mut app: App, size: (u16, u16), found: Vec<Found>) -> App {
    render(&mut app, size);
    keys(&mut app, "A");
    answer_search(&mut app, found);

    app
}

fn searching(size: (u16, u16)) -> App {
    searching_for(manifest_app(), size, vec![hit("jade"), hit("balm")])
}

fn asked_after_resting(app: &mut App) -> Vec<PageRequest> {
    let start = later();
    let at_once = app.take_commands(start);
    let rested = app.take_commands(start + Duration::from_millis(200));

    at_once
        .into_iter()
        .chain(rested)
        .filter_map(|command| match command {
            Command::ProjectPage(request) => Some(request),
            _ => None,
        })
        .collect()
}

fn answer(app: &mut App, request: PageRequest) {
    let mut page = project_page();
    page.id.clone_from(&request.project);
    page.slug.clone_from(&request.project);
    page.title = format!("The {} page", request.project);
    app.on_reply(Reply::ProjectPage(request, Ok(Box::new(page))));
    app.take_commands(later());
}

fn shown_beside(app: &mut App) -> String {
    let asked = asked_after_resting(app);
    let projects: Vec<String> = asked
        .into_iter()
        .map(|request| {
            let project = request.project.clone();
            answer(app, request);
            project
        })
        .collect();

    projects.join(" ")
}

#[test]
fn the_selected_result_is_shown_beside_the_results_once_the_cursor_rests() {
    let mut app = searching(WIDE);
    let start = later();
    assert!(app
        .take_commands(start)
        .iter()
        .all(|command| !matches!(command, Command::ProjectPage(_))));

    let screen = render(&mut app, WIDE);
    assert!(screen.contains("balm"), "{screen}");
    assert_eq!(screen.matches("a mod").count(), 3, "{screen}");

    assert_eq!(shown_beside(&mut app), "jade");

    let screen = render(&mut app, WIDE);
    for wanted in [
        "The jade page",
        "Aesthetic technology",
        "Welcome to",
        "balm",
    ] {
        assert!(screen.contains(wanted), "{wanted}: {screen}");
    }
    assert!(matches!(app.page(), Page::Add(_)));
}

#[test]
fn a_narrow_window_shows_the_results_alone() {
    let mut app = searching(NARROW);

    assert_eq!(shown_beside(&mut app), "");

    let screen = render(&mut app, NARROW);
    assert!(!screen.contains("The jade page"), "{screen}");
    assert_eq!(screen.matches("a mod").count(), 2, "{screen}");
}

#[test]
fn the_page_follows_the_selection_and_is_not_asked_for_twice() {
    let mut app = searching(WIDE);
    press(&mut app, &[KeyCode::Down, KeyCode::Down]);
    assert_eq!(shown_beside(&mut app), "jade");

    press(&mut app, &[KeyCode::Down]);
    assert_eq!(shown_beside(&mut app), "balm");
    assert!(render(&mut app, WIDE).contains("The balm page"));

    press(&mut app, &[KeyCode::Up]);
    assert_eq!(shown_beside(&mut app), "");
    assert!(render(&mut app, WIDE).contains("The jade page"));
}

#[test]
fn enter_goes_into_the_page_beside_and_esc_comes_back() {
    let mut app = searching(WIDE);
    press(&mut app, &[KeyCode::Down, KeyCode::Down]);
    shown_beside(&mut app);

    press(&mut app, &[KeyCode::Enter]);
    assert!(matches!(app.page(), Page::Project(_)));
    let screen = render(&mut app, WIDE);
    assert!(screen.contains("The jade page"), "{screen}");
    assert!(screen.contains("balm"), "{screen}");
    assert_eq!(shown_beside(&mut app), "");

    press(&mut app, &[KeyCode::Esc]);
    assert!(matches!(app.page(), Page::Add(_)));
    assert_eq!(shown_beside(&mut app), "");
    assert!(render(&mut app, WIDE).contains("The jade page"));
}

#[test]
fn the_page_beside_shows_no_selected_row() {
    let mut app = searching(WIDE);
    shown_beside(&mut app);

    let reversed = |app: &mut App| {
        let (column, row) = place_of(app, WIDE, " Add ");
        drawn(app, WIDE)[(column + 60, row)]
            .modifier
            .contains(Modifier::REVERSED)
    };
    assert!(!reversed(&mut app));

    press(&mut app, &[KeyCode::Down, KeyCode::Down, KeyCode::Enter]);
    assert!(reversed(&mut app));
}

#[test]
fn a_click_on_the_page_beside_works_at_once() {
    let mut app = searching(WIDE);
    shown_beside(&mut app);

    click(&mut app, WIDE, "Versions");

    assert!(matches!(app.page(), Page::Project(_)));
    assert!(render(&mut app, WIDE).contains("6.0.11"));
}

#[test]
fn a_click_on_another_result_leaves_the_page_for_it() {
    let mut app = searching(WIDE);
    press(&mut app, &[KeyCode::Down, KeyCode::Down]);
    shown_beside(&mut app);
    press(&mut app, &[KeyCode::Enter]);

    click(&mut app, WIDE, "balm");

    let Page::Project(view) = app.page() else {
        panic!("not on the page")
    };
    assert_eq!(view.request.project, "balm");
    press(&mut app, &[KeyCode::Esc]);
    assert!(matches!(app.page(), Page::Add(_)));
}

#[test]
fn the_wheel_over_the_page_beside_leaves_the_selection_alone() {
    let mut app = searching(WIDE);
    shown_beside(&mut app);
    render(&mut app, WIDE);

    mouse(&mut app, MouseEventKind::ScrollDown, (120, 20), later());

    let Page::Add(add) = app.page() else {
        panic!("not adding")
    };
    assert_eq!(add.results.selected, 0);

    mouse(&mut app, MouseEventKind::ScrollDown, (10, 20), later());
    let Page::Add(add) = app.page() else {
        panic!("not adding")
    };
    assert_eq!(add.results.selected, 1);
}

#[test]
fn github_without_a_token_is_looked_up_only_once_opened() {
    let repository = Found::new(
        "owner/tool",
        Then::Open(Drill::Releases {
            repository: "owner/tool".into(),
        }),
    );
    let app = manifest_app().with_unasked_lookups(|_| false);
    let mut app = searching_for(app, WIDE, vec![repository]);
    while !matches!(app.page(), Page::Add(add) if add.source() == SourceKind::GitHub) {
        press(&mut app, &[KeyCode::Tab]);
    }
    let repository = Found::new(
        "owner/tool",
        Then::Open(Drill::Releases {
            repository: "owner/tool".into(),
        }),
    );
    answer_search(&mut app, vec![repository]);

    assert_eq!(shown_beside(&mut app), "");
    let screen = render(&mut app, WIDE);
    assert!(!screen.contains("⏳"), "{screen}");

    press(&mut app, &[KeyCode::Down, KeyCode::Down, KeyCode::Enter]);
    assert_eq!(shown_beside(&mut app), "owner/tool");
}
