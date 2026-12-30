mod common;

use std::time::Instant;

use common::*;
use mcman_editing::{
    candidate::Candidate,
    find::{NextStep, SearchResult},
    source_kind::SourceKind,
};
use mcman_model::addons::{papermc::PaperMcAddon, AddonSource};
use mcman_tui::{App, Browsing, IconSet, Page, Painter, Settings, WorkerRequest};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui_image::picker::{Picker, ProtocolType};

fn window_of(app: &App) -> (SourceKind, Vec<SourceKind>, String) {
    let Page::Add(add) = app.page() else {
        panic!("not adding")
    };

    (
        add.source(),
        add.sources.clone(),
        add.input.value().to_owned(),
    )
}

#[test]
fn search_waits_for_a_pause_and_shows_results() {
    let mut app = manifest_app();
    app.take_commands(Instant::now());
    search(&mut app, "io");
    assert!(app.take_commands(Instant::now()).is_empty());

    let sent = answer_search(&mut app, vec![hit("Iris Shaders")]);
    let WorkerRequest::Find { request, .. } = sent else {
        panic!("a search")
    };
    assert_eq!(request.text, "io");
    assert_eq!(request.source, SourceKind::Modrinth);

    for size in SIZES {
        let screen = render(&mut app, size);
        assert!(
            screen.contains("📂 mods › 🟢 Modrinth") && screen.contains("Iris Shaders"),
            "{screen}"
        );
        assert!(screen.contains("1.2M"), "{screen}");
    }
}

#[test]
fn a_search_with_nothing_to_open_does_not_offer_to() {
    let mut app = manifest_app();
    app.take_commands(Instant::now());
    search(&mut app, "io");

    answer_search(&mut app, Vec::new());

    let screen = render(&mut app, (80, 24));
    assert!(!screen.contains("enter open"), "{screen}");
}

#[test]
fn tab_goes_round_the_sources_and_keeps_the_text() {
    let mut app = App::browsing(Browsing::default());
    app.search_or_open("");
    keys(&mut app, "sodium");
    let (first, sources, _) = window_of(&app);

    press(&mut app, &[KeyCode::Tab]);
    let (second, _, text) = window_of(&app);
    assert_eq!(second, sources[1]);
    assert_eq!(text, "sodium");

    app.on_key(KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT));
    assert_eq!(window_of(&app).0, first);
}

#[test]
fn only_sources_the_pack_can_hold_are_offered() {
    let mut app = manifest_app();
    search(&mut app, "");
    assert_eq!(
        window_of(&app).1,
        [
            SourceKind::Modrinth,
            SourceKind::CurseForge,
            SourceKind::GitHub,
            SourceKind::Maven,
            SourceKind::Url,
            SourceKind::File,
            SourceKind::Folder,
            SourceKind::NeoForge,
        ]
    );

    let mut app = packwiz_app();
    search(&mut app, "");
    assert_eq!(
        window_of(&app).1,
        [
            SourceKind::Modrinth,
            SourceKind::CurseForge,
            SourceKind::GitHub,
            SourceKind::Maven,
            SourceKind::Url,
        ]
    );

    let mut app = app_of(
        "platform minecraft version=\"1.21.1\"\nplatform paper\ndir plugins {\n}\n",
        "mcman.kdl".as_ref(),
    );
    search(&mut app, "");
    let sources = window_of(&app).1;
    assert!(
        sources.contains(&SourceKind::Hangar) && sources.contains(&SourceKind::PaperMc),
        "{sources:?}"
    );
}

#[test]
fn a_pasted_link_picks_its_source_and_replaces_what_was_typed() {
    let mut app = manifest_app();
    search(&mut app, "sod");
    app.on_paste("https://github.com/CaffeineMC/sodium");

    let (source, _, text) = window_of(&app);
    assert_eq!(source, SourceKind::GitHub);
    assert_eq!(text, "https://github.com/CaffeineMC/sodium");
}

#[test]
fn a_link_the_pack_cannot_hold_says_so() {
    let mut app = manifest_app();
    search(&mut app, "");
    app.on_paste("https://hangar.papermc.io/ViaVersion/ViaVersion");

    let screen = render(&mut app, (80, 24));
    assert!(screen.contains("cannot hold a Hangar"), "{screen}");
    assert!(app
        .take_commands(later())
        .iter()
        .all(|command| !matches!(command, WorkerRequest::Find { .. })));
}

#[test]
fn a_drilled_list_goes_back_to_the_results_before_it() {
    let mut app = manifest_app();
    search(&mut app, "repo");
    let repository = SearchResult::new(
        "owner/repo",
        NextStep::Open(mcman_editing::find::GitHubListing::Releases {
            repository: "owner/repo".parse().expect("a repository"),
        }),
    );
    answer_search(&mut app, vec![repository]);
    press(&mut app, &[KeyCode::Enter]);
    assert!(matches!(app.page(), Page::Project(_)));
    app.take_commands(later());
    keys(&mut app, "a");
    answer_search(&mut app, vec![hit("v1.0")]);

    let screen = render(&mut app, (80, 24));
    assert!(screen.contains("v1.0"), "{screen}");

    press(&mut app, &[KeyCode::Esc]);
    assert!(matches!(app.page(), Page::Project(_)));
    press(&mut app, &[KeyCode::Esc]);
    let screen = render(&mut app, (80, 24));
    assert!(
        !screen.contains("v1.0") && screen.contains("owner/repo"),
        "{screen}"
    );
    press(&mut app, &[KeyCode::Esc]);
    assert!(matches!(app.page(), Page::AddMenu(_)));
    press(&mut app, &[KeyCode::Esc]);
    assert!(matches!(app.page(), Page::Tree));
}

#[test]
fn an_answer_to_an_older_search_is_dropped() {
    let mut app = manifest_app();
    search(&mut app, "ab");
    let sent = app.take_commands(later());
    let Some(WorkerRequest::Find { generation, .. }) = sent.last() else {
        panic!("a search")
    };
    keys(&mut app, "c");
    app.on_reply(mcman_tui::Reply::Found(*generation, Ok(vec![hit("stale")])));
    app.take_commands(later());
    app.on_reply(mcman_tui::Reply::Found(*generation, Ok(vec![hit("stale")])));

    assert!(!render(&mut app, (80, 24)).contains("stale"));
}

fn two_results(settings: Settings) -> App {
    let mut kitty = Picker::halfblocks();
    kitty.set_protocol_type(ProtocolType::Kitty);
    let mut app = manifest_app()
        .with_settings(settings, None)
        .with_painter(Some(Painter::new(kitty, (0, 0, 0))));
    search(&mut app, "io");
    let mut pictured = hit("Iris Shaders");
    pictured.icon = Some("https://i.example/iris.png".into());
    pictured.description = "shaders ".repeat(40);
    answer_search(&mut app, vec![pictured, hit("Indium")]);

    app
}

#[test]
fn a_result_is_two_lines_beside_its_icon() {
    let mut app = two_results(Settings {
        icons: Some(IconSet::Original),
        ..Settings::default()
    });

    let size = (80, 24);
    let (column, row) = place_of(&mut app, size, "Iris Shaders");
    assert_eq!(
        place_of(&mut app, size, "shaders shaders"),
        (column, row + 1)
    );
    assert_eq!(place_of(&mut app, size, "Indium"), (column, row + 2));
    assert_eq!(place_of(&mut app, size, "╭──╮"), (column - 5, row));
}

#[test]
fn names_only_leaves_no_room_for_icons() {
    let mut app = two_results(Settings {
        icons: Some(IconSet::Original),
        images: false,
        ..Settings::default()
    });

    let screen = render(&mut app, (80, 24));
    assert!(!screen.contains("╭──╮"), "{screen}");
    assert_eq!(place_of(&mut app, (80, 24), "Indium").0, 1);
}

#[test]
fn what_is_about_to_be_added_says_where_it_is_from() {
    let mut app = manifest_app();
    search(&mut app, "x");
    answer_search(&mut app, vec![hit("appleskin")]);
    press(&mut app, &[KeyCode::Enter, KeyCode::Char('a')]);

    let screen = render(&mut app, (80, 24));
    assert!(screen.contains("source   🟢 Modrinth"), "{screen}");
}

#[test]
fn the_source_menu_has_what_the_pack_can_hold_and_no_row_of_sources_follows() {
    let mut app = manifest_app();
    keys(&mut app, "A");
    let menu = render(&mut app, (80, 24));
    for source in [
        "modrinth",
        "curseforge",
        "github",
        "maven",
        "download",
        "file",
        "folder",
    ] {
        assert!(menu.contains(source), "lacks {source}:\n{menu}");
    }
    assert!(
        !menu.contains("hangar") && !menu.contains("papermc"),
        "{menu}"
    );

    press(&mut app, &[KeyCode::Down, KeyCode::Down, KeyCode::Enter]);
    assert_eq!(window_of(&app).0, SourceKind::GitHub);
    let screen = render(&mut app, (80, 24));
    assert!(screen.contains("🐙 GitHub"), "{screen}");
    assert!(!screen.contains("Modrinth"), "{screen}");
    press(&mut app, &[KeyCode::Tab, KeyCode::Up]);
    assert_eq!(window_of(&app).0, SourceKind::GitHub);

    press(&mut app, &[KeyCode::Esc]);
    assert!(matches!(app.page(), Page::AddMenu(_)));
    press(&mut app, &[KeyCode::Esc]);
    assert!(matches!(app.page(), Page::Tree));
}

#[test]
fn a_server_jar_is_picked_with_one_more_enter() {
    let mut app = app_of(
        "platform minecraft version=\"1.21.1\"\nplatform paper\ndir plugins {\n}\n",
        "mcman.kdl".as_ref(),
    );
    keys(&mut app, "A");
    press(&mut app, &[KeyCode::End, KeyCode::Enter]);
    assert_eq!(window_of(&app).0, SourceKind::PaperMc);
    let paper = Candidate::from(AddonSource::PaperMc(PaperMcAddon {
        project: "paper".to_owned(),
        version: None,
        build: None,
        channel: None,
    }));
    answer_search(
        &mut app,
        vec![SearchResult::new("paper", NextStep::Add(paper))],
    );
    press(&mut app, &[KeyCode::Enter]);

    assert!(matches!(app.page(), Page::Confirm(_)));
}
