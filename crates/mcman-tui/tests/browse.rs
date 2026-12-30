mod common;

use std::path::PathBuf;

use common::*;
use mcman_editing::{find::FindRequest, project_page::PageRequest, source_kind::SourceKind};
use mcman_tui::{App, Browsing, Page, Reply, WorkerRequest};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

const SIZE: (u16, u16) = (80, 24);

fn browsing() -> Browsing {
    Browsing {
        folder: PathBuf::from("."),
        ..Browsing::default()
    }
}

fn on(text: &str) -> App {
    let mut app = App::browsing(browsing());
    app.search_or_open(text);

    app
}

fn searched(app: &mut App) -> FindRequest {
    app.take_commands(later())
        .into_iter()
        .find_map(|command| match command {
            WorkerRequest::Find { request, .. } => Some(*request),
            _ => None,
        })
        .expect("a search")
}

fn asked_for(app: &mut App) -> PageRequest {
    app.take_commands(later())
        .into_iter()
        .find_map(|command| match command {
            WorkerRequest::ProjectPage(request) => Some(request),
            _ => None,
        })
        .expect("a project page")
}

fn downloads(app: &mut App) -> Vec<(String, String)> {
    app.take_commands(later())
        .into_iter()
        .filter_map(|command| match command {
            WorkerRequest::Download { release, .. } => {
                Some((release.version_number, release.file_name))
            }
            _ => None,
        })
        .collect()
}

fn on_create(address: &str) -> App {
    let mut app = on(address);
    answer_project(&mut app, project_page());

    app
}

#[test]
fn it_opens_on_a_search_of_every_site_with_nothing_filtered() {
    let mut app = on("");
    let request = searched(&mut app);

    assert_eq!(request.source, SourceKind::Modrinth);
    assert_eq!(request.kind, None);
    assert_eq!(request.header.minecraft, None);
    assert!(request.header.loaders.is_empty());
    let screen = render(&mut app, SIZE);
    for part in [
        "browse",
        "Modrinth",
        "CurseForge",
        "Hangar",
        "SpigotMC",
        "GitHub",
        "esc quit",
    ] {
        assert!(screen.contains(part), "lacks {part}:\n{screen}");
    }
    for part in ["Maven", "use file", "into", "mods/", "💾"] {
        assert!(!screen.contains(part), "has {part}:\n{screen}");
    }
}

#[test]
fn words_are_searched_for_within_the_filters() {
    let mut app = App::browsing(Browsing {
        minecraft: Some("1.21.1".into()),
        loader: Some("fabric".into()),
        ..browsing()
    });
    app.search_or_open("create");
    let request = searched(&mut app);

    assert_eq!(request.text, "create");
    assert_eq!(request.header.minecraft.as_deref(), Some("1.21.1"));
    assert_eq!(request.header.loaders, ["fabric"]);
    assert!(render(&mut app, SIZE).contains("1.21.1 · fabric"));
}

#[test]
fn an_address_opens_the_page_itself() {
    for (text, source, project) in [
        ("modrinth/create", SourceKind::Modrinth, "create"),
        ("modrinth.com/mod/create", SourceKind::Modrinth, "create"),
        ("https://github.com/a/b", SourceKind::GitHub, "a/b"),
        ("hangar/ViaVersion", SourceKind::Hangar, "ViaVersion"),
        ("curseforge/jei", SourceKind::CurseForge, "jei"),
    ] {
        let mut app = on(text);
        let request = asked_for(&mut app);

        assert!(matches!(app.page(), Page::Project(_)), "{text}");
        assert_eq!(
            (request.source, request.project.as_str()),
            (source, project)
        );
        assert!(request.loaders.is_empty() && request.minecraft.is_none());
    }
}

#[test]
fn a_pasted_or_typed_address_opens_its_page() {
    let mut app = on("");
    app.on_paste("https://modrinth.com/mod/create");
    assert_eq!(asked_for(&mut app).project, "create");

    let mut app = on("");
    keys(&mut app, "modrinth/create");
    press(&mut app, &[KeyCode::Enter]);
    assert_eq!(asked_for(&mut app).project, "create");
}

#[test]
fn the_page_offers_the_download_and_nothing_about_a_pack() {
    let mut app = on_create("modrinth/create");
    let screen = render(&mut app, SIZE);

    assert!(
        screen.contains("Download") && screen.contains("6.0.11"),
        "{screen}"
    );
    assert!(screen.contains("Minecraft 1.21.1"), "{screen}");
    assert!(screen.contains("› Create"), "{screen}");
    for part in ["Add", "Delete", "? keys"] {
        assert!(!screen.contains(part), "has {part}:\n{screen}");
    }
    keys(&mut app, "ads?");
    assert!(matches!(app.page(), Page::Project(_)));

    press(&mut app, &[KeyCode::Enter]);
    assert_eq!(downloads(&mut app), [("6.0.11".into(), "f.jar".into())]);
    assert!(render(&mut app, SIZE).contains("downloading"));
    press(&mut app, &[KeyCode::Enter]);
    assert!(downloads(&mut app).is_empty(), "one at a time");

    app.on_reply(Reply::Downloaded(Ok("./f.jar".into())));
    let screen = render(&mut app, SIZE);
    assert!(screen.contains("saved ./f.jar"), "{screen}");
    assert_eq!(app.saved_files(), [PathBuf::from("./f.jar")]);
}

#[test]
fn a_download_that_fails_says_why() {
    let mut app = on_create("modrinth/create");
    press(&mut app, &[KeyCode::Enter]);
    app.on_reply(Reply::Downloaded(Err("f.jar is already there".into())));

    assert!(render(&mut app, SIZE).contains("f.jar is already there"));
    assert!(app.saved_files().is_empty());
}

#[test]
fn a_version_in_the_address_is_the_one_downloaded() {
    let mut app = on_create("modrinth.com/mod/create/version/6.0.10");
    press(&mut app, &[KeyCode::Enter]);

    assert_eq!(downloads(&mut app), [("6.0.10".into(), "f.jar".into())]);
}

#[test]
fn each_version_says_what_it_runs_on_and_can_be_downloaded() {
    let mut app = on_create("modrinth/create");
    press(&mut app, &[KeyCode::Down, KeyCode::Right, KeyCode::Down]);
    let screen = render(&mut app, SIZE);
    assert!(screen.contains("Minecraft 1.21.1   neoforge"), "{screen}");
    assert!(screen.contains("2026-04-21  neoforge"), "{screen}");
    assert!(screen.contains("enter download 6.0.11"), "{screen}");

    press(&mut app, &[KeyCode::Down, KeyCode::Enter]);
    assert_eq!(downloads(&mut app), [("6.0.10".into(), "f.jar".into())]);
}

#[test]
fn a_release_with_several_files_asks_which() {
    let mut app = on("github/a/b");
    let mut page = project_page();
    let mut other = newer("6.0.11");
    other.file_name = "other.jar".into();
    page.releases[0].other_files = vec![other];
    answer_project(&mut app, page);

    press(&mut app, &[KeyCode::Enter]);
    assert!(matches!(app.page(), Page::Choose(_)));
    let screen = render(&mut app, SIZE);
    assert!(screen.contains("other.jar"), "{screen}");
    assert!(screen.contains("enter download"), "{screen}");
    press(&mut app, &[KeyCode::Down, KeyCode::Enter]);
    assert_eq!(downloads(&mut app), [("6.0.11".into(), "other.jar".into())]);
}

#[test]
fn a_result_opens_its_page_and_is_never_added() {
    let mut app = on("create");
    answer_search(&mut app, vec![hit("create")]);
    let screen = render(&mut app, SIZE);
    assert!(!screen.contains('➕'), "{screen}");
    app.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT));

    assert!(matches!(app.page(), Page::Project(_)));
    assert_eq!(asked_for(&mut app).project, "create");
    assert!(app.document().changes().is_empty());
}

#[test]
fn escape_goes_back_to_the_search_and_then_leaves() {
    let mut app = on_create("modrinth/create");
    press(&mut app, &[KeyCode::Esc]);
    assert!(matches!(app.page(), Page::Add(_)) && !app.has_quit());

    press(&mut app, &[KeyCode::Backspace]);
    app.on_key(KeyEvent::new(KeyCode::Char('t'), KeyModifiers::CONTROL));
    assert!(matches!(app.page(), Page::Add(_)) && !app.has_quit());
    press(&mut app, &[KeyCode::Esc]);
    assert!(app.has_quit());

    let mut app = on_create("modrinth/create");
    keys(&mut app, "q");
    assert!(app.has_quit());
}

#[test]
fn a_link_with_nothing_to_browse_says_so() {
    let mut app = on("https://example.com/a.jar");

    let screen = render(&mut app, SIZE);
    assert!(screen.contains("nothing to browse"), "{screen}");
}

#[test]
fn the_browsing_pages_are_there_at_every_size() {
    for size in SIZES {
        let mut app = on_create("modrinth/create");
        let screen = render(&mut app, size);

        assert!(screen.contains("Download"), "{size:?}:\n{screen}");
    }
}
