mod common;

use common::*;
use mcman_tui::{App, IconSet, Page, WorkerRequest};
use ratatui::crossterm::event::KeyCode;

const SIZE: (u16, u16) = (80, 24);

fn on_create() -> App {
    let mut app = manifest_app();
    looked_up(&mut app);
    keys(&mut app, "j");
    press(&mut app, &[KeyCode::Enter]);

    app
}

fn on_line(line: &str) -> App {
    let manifest = format!("platform minecraft version=\"1.21.1\"\ndir mods {{\n\t{line}\n}}\n");
    let folder = tempfile::tempdir().unwrap();
    let mut app = app_of(&manifest, &folder.path().join("mcman.kdl"));
    press(&mut app, &[KeyCode::Right, KeyCode::Down, KeyCode::Enter]);

    app
}

fn is_on_an_addon_page(app: &App) -> bool {
    matches!(app.page(), Page::Entry(_))
}

fn menu_of(screen: &str) -> Vec<String> {
    screen
        .lines()
        .skip(2)
        .map(|line| {
            let words: Vec<&str> = line.split_whitespace().collect();

            words.join(" ")
        })
        .take_while(|line| !line.contains("? keys"))
        .map(|line| line.trim_end_matches(['─', '-', ' ']).to_owned())
        .filter(|line| !line.is_empty())
        .collect()
}

#[test]
fn a_mod_has_its_fields_then_its_buttons_then_what_is_only_read() {
    let mut app = on_create();
    for size in [(80, 24), (50, 20)] {
        let screen = render(&mut app, size);

        assert_eq!(
            menu_of(&screen),
            [
                "version 6.0.10 ▾",
                "side both ▾",
                "channel not set ▾",
                "[ Move ] [ Delete ]",
                "from",
                "🟢 Modrinth ›",
                "needed by",
                "📦 🟢 Create: Aeronautics 1.2.0 🆙",
            ],
            "{screen}"
        );
    }
}

#[test]
fn a_downloaded_mod_can_be_carried_to_another_folder_in_the_tree() {
    let mut app = manifest_app();
    keys(&mut app, "jm");

    press(&mut app, &[KeyCode::End, KeyCode::Enter]);

    let changed = changed_text(&app);
    assert!(
        changed.contains("use modrinth spark\n\t\tuse modrinth create version=\"6.0.10\""),
        "{changed}"
    );
}

#[test]
fn a_mod_with_nowhere_else_to_go_has_no_move_row() {
    let manifest = "platform minecraft version=\"1.21.1\"\nuse modrinth sodium\n";
    let mut app = app_of(manifest, "mcman.kdl".as_ref());
    keys(&mut app, "j");
    press(&mut app, &[KeyCode::Enter]);
    assert!(is_on_an_addon_page(&app));

    let screen = render(&mut app, SIZE);
    assert!(screen.contains("Delete"), "{screen}");
    assert!(!screen.contains("Move"), "{screen}");

    keys(&mut app, "m");
    assert!(is_on_an_addon_page(&app));
}

#[test]
fn every_page_of_a_thing_that_can_go_elsewhere_has_the_move_row() {
    let manifest = "platform fabric\ngroup a {\n\ttarget client path=\"./c\"\n\tdir mods {\n\t}\n}\ngroup b {\n}\n";
    for (down, name) in [(1, "platform"), (2, "group"), (3, "target"), (4, "folder")] {
        let mut app = app_of(manifest, "mcman.kdl".as_ref());
        press(&mut app, &[KeyCode::Home]);
        press(&mut app, &vec![KeyCode::Down; down]);
        keys(&mut app, "e");

        let screen = render(&mut app, SIZE);
        assert!(screen.contains("Move"), "{name}: {screen}");
    }
}

#[test]
fn only_places_that_can_hold_a_row_are_offered_to_it() {
    let manifest = "group a {\n\ttarget client path=\"./c\"\n}\ngroup b {\n\tdir mods {\n\t}\n}\n";
    let mut app = app_of(manifest, "mcman.kdl".as_ref());
    press(&mut app, &[KeyCode::Home, KeyCode::Down, KeyCode::Down]);
    keys(&mut app, "em");

    let screen = render(&mut app, SIZE);
    assert!(matches!(app.page(), Page::Destination { .. }), "{screen}");
    assert!(screen.contains('b'), "{screen}");
    assert!(!screen.contains("mods"), "{screen}");

    press(&mut app, &[KeyCode::End, KeyCode::Enter]);
    let changed = changed_text(&app);
    assert!(
        changed.contains("group b {\n\tdir mods {\n\t}\n\ttarget client path=\"./c\"\n}"),
        "{changed}"
    );
}

#[test]
fn the_side_is_chosen_from_a_popup_without_leaving_the_page() {
    let mut app = on_create();
    press(&mut app, &[KeyCode::Down, KeyCode::Enter]);
    let screen = render(&mut app, SIZE);
    assert!(screen.contains("✅ inherit"), "{screen}");

    press(&mut app, &[KeyCode::Down, KeyCode::Enter]);
    assert!(is_on_an_addon_page(&app));
    assert!(changed_text(&app).contains("create version=\"6.0.10\" meta:side=client"));
    assert!(render(&mut app, SIZE).contains("client"));

    keys(&mut app, "s");
    press(&mut app, &[KeyCode::Up, KeyCode::Enter]);
    assert!(
        app.document().changes().is_empty(),
        "inherit is left unwritten"
    );
}

#[test]
fn the_side_popup_opens_over_the_tree_too() {
    let mut app = manifest_app();
    looked_up(&mut app);
    keys(&mut app, "js");
    let screen = render(&mut app, SIZE);
    assert!(matches!(app.page(), Page::Tree));
    assert!(screen.contains("✅ inherit"), "{screen}");

    press(&mut app, &[KeyCode::Esc]);
    assert!(app.document().changes().is_empty());
    assert!(!render(&mut app, SIZE).contains("inherit"));

    keys(&mut app, "s");
    press(&mut app, &[KeyCode::Down, KeyCode::Enter]);
    assert!(changed_text(&app).contains("create version=\"6.0.10\" meta:side=client"));
}

#[test]
fn a_click_on_a_row_acts_on_it() {
    let mut app = on_create();
    render(&mut app, SIZE);
    click(&mut app, SIZE, "side");
    click(&mut app, SIZE, "client");

    assert!(changed_text(&app).contains("meta:side=client"));
}

#[test]
fn the_move_row_moves_the_mod_and_stays_on_its_page() {
    let mut app = on_create();
    click(&mut app, SIZE, "Move");
    assert!(matches!(app.page(), Page::Destination { .. }));
    press(&mut app, &[KeyCode::Down, KeyCode::Enter]);

    assert!(is_on_an_addon_page(&app));
    let text = changed_text(&app);
    let (before, after) = text.split_once("meta:side=client {").unwrap();
    assert!(!before.contains("create version"), "{text}");
    assert!(after.contains("create version"), "{text}");
    assert!(render(&mut app, SIZE).contains("client"));
}

#[test]
fn what_needs_it_opens_over_the_page_and_goes_back_to_it() {
    let mut app = on_create();
    press(&mut app, &[KeyCode::End, KeyCode::Enter]);
    let screen = render(&mut app, SIZE);
    assert!(screen.contains("› Create: Aeronautics"), "{screen}");
    assert!(!screen.contains("needed by"), "{screen}");

    press(&mut app, &[KeyCode::Esc]);
    assert!(render(&mut app, SIZE).contains("needed by"));
}

#[test]
fn removing_goes_back_to_the_tree() {
    for by_key in [true, false] {
        let mut app = on_create();
        if by_key {
            keys(&mut app, "d");
        } else {
            click(&mut app, SIZE, "Delete");
        }

        assert!(matches!(app.page(), Page::Tree));
        assert!(!changed_text(&app).contains("modrinth create version"));
    }
}

#[test]
fn a_version_is_taken_from_its_list() {
    let mut app = on_create();
    press(&mut app, &[KeyCode::Enter]);
    answer_project(&mut app, project_page());
    let screen = render(&mut app, SIZE);
    assert!(screen.contains("enter use 6.0.11"), "{screen}");
    assert!(screen.contains("● 6.0.10"), "{screen}");

    press(&mut app, &[KeyCode::Down]);
    assert!(!render(&mut app, SIZE).contains("enter use"));
    press(&mut app, &[KeyCode::Enter]);
    assert!(app.document().changes().is_empty());

    press(&mut app, &[KeyCode::Up, KeyCode::Enter]);
    assert!(changed_text(&app).contains("create version=\"6.0.11\""));
    press(&mut app, &[KeyCode::Esc]);
    assert!(is_on_an_addon_page(&app));
    assert!(render(&mut app, SIZE).contains("6.0.11"));
}

#[test]
fn a_newer_version_is_marked_and_u_takes_it() {
    let mut app = manifest_app();
    looked_up(&mut app);
    keys(&mut app, "jj");
    press(&mut app, &[KeyCode::Enter]);
    let screen = render(&mut app, SIZE);
    assert!(screen.contains("update to 1.3.0"), "{screen}");

    keys(&mut app, "u");
    let manifest = app.document().manifest().expect("a manifest");
    assert_eq!(manifest.entries_to_resolve_again().len(), 1);
    let screen = render(&mut app, SIZE);
    assert!(menu_of(&screen)[0].starts_with("version 1.3.0"), "{screen}");
    assert!(screen.contains("🆙 1"), "and says so:\n{screen}");
}

#[test]
fn a_file_of_your_own_is_previewed_from_its_from_row() {
    let mut app = on_line("use file \"./a.txt\"");
    let screen = render(&mut app, SIZE);
    assert_eq!(
        menu_of(&screen),
        [
            "side both ▾",
            "path a.txt",
            "url not set",
            "overwrite yes ▾",
            "[ Move ] [ Delete ]",
            "from",
            "🪛 a.txt ›",
        ],
        "{screen}"
    );

    click(&mut app, SIZE, "🪛 a.txt ›");
    assert!(matches!(app.page(), Page::Preview(_)));
    press(&mut app, &[KeyCode::Esc]);
    assert!(is_on_an_addon_page(&app));
}

#[test]
fn overwrite_is_only_written_when_it_is_no() {
    let mut app = on_line("use file \"./a.txt\"");
    click(&mut app, SIZE, "overwrite");
    press(&mut app, &[KeyCode::Down, KeyCode::Enter]);
    assert!(changed_text(&app).contains("meta:overwrite=#false"));

    press(&mut app, &[KeyCode::Enter, KeyCode::Up, KeyCode::Enter]);
    assert!(app.document().changes().is_empty());
}

#[test]
fn the_rows_are_the_fields_of_that_kind_of_line() {
    for (line, parts) in [
        (
            "use github \"a/b\" tag=\"v1\"",
            &["🐙 GitHub ›", "tag v1", "asset not set"][..],
        ),
        (
            "use jenkins \"https://ci.example.com\" job=\"Vault\" build=\"129\"",
            &["🤵 Jenkins", "build 129", "job Vault", "artifact not set"],
        ),
        (
            "use download \"https://example.com/a.jar\"",
            &["🔗 URL", "path a.jar"],
        ),
        ("use hangar ViaVersion version=\"5\"", &["🛫 Hangar ›"]),
    ] {
        let mut app = on_line(line);
        let screen = render(&mut app, SIZE);
        let menu = menu_of(&screen);
        for part in parts {
            assert!(menu.iter().any(|row| row.starts_with(part)), "{screen}");
        }
    }
}

#[test]
fn a_line_without_a_version_says_it_takes_the_latest() {
    let mut app = on_line("use github \"a/b\"");
    let screen = render(&mut app, SIZE);

    assert!(menu_of(&screen)[0].starts_with("tag latest"), "{screen}");
    assert!(is_dim(&mut app, SIZE, "latest"), "{screen}");
}

#[test]
fn a_value_is_typed_into_its_row() {
    let mut app = on_line("use github \"a/b\" tag=\"v1\"");
    press(&mut app, &[KeyCode::Down, KeyCode::Down]);
    press(&mut app, &[KeyCode::Enter]);
    keys(&mut app, "x.jar");
    press(&mut app, &[KeyCode::Esc]);
    assert!(app.document().changes().is_empty());

    press(&mut app, &[KeyCode::Enter]);
    keys(&mut app, "a.jar");
    assert!(render(&mut app, SIZE).contains("enter set"));
    press(&mut app, &[KeyCode::Enter]);
    assert!(changed_text(&app).contains("asset=a.jar"));
}

#[test]
fn a_broken_line_says_what_is_wrong_and_can_be_deleted() {
    let mut app = on_line("use nonsense thing");
    let screen = render(&mut app, SIZE);
    assert!(screen.contains("unknown source `nonsense`"), "{screen}");
    assert!(screen.contains("Delete"), "{screen}");
    assert!(!screen.contains("side"), "{screen}");

    press(&mut app, &[KeyCode::End, KeyCode::Enter]);
    assert!(!changed_text(&app).contains("nonsense"));
}

#[test]
fn the_source_row_opens_the_page_of_the_mod() {
    let mut app = manifest_app();
    keys(&mut app, "j");
    open_mod_page(&mut app);

    assert!(matches!(app.page(), Page::Project(_)));
    assert!(app.take_commands(later()).iter().any(
        |command| matches!(command, WorkerRequest::ProjectPage(request) if request.project == "create")
    ));
    press(&mut app, &[KeyCode::Esc]);
    assert!(is_on_an_addon_page(&app));
}

#[test]
fn every_kind_of_line_says_where_it_is_from() {
    for (line, source) in [
        ("use modrinth create", "🟢 Modrinth ›"),
        ("use curseforge jei", "🔥 CurseForge ›"),
        ("use hangar ViaVersion", "🛫 Hangar ›"),
        ("use github \"a/b\"", "🐙 GitHub ›"),
        ("use maven group=\"a.b\" artifact=\"c\"", "🪶 Maven"),
        (
            "use jenkins \"https://ci.example.com\" job=\"Vault\"",
            "🤵 Jenkins",
        ),
        ("use papermc velocity", "📰 PaperMC"),
        ("use fabric server", "🧵 Fabric"),
        ("use buildtools", "🚰 BuildTools"),
        ("use git \"https://example.com/a.git\"", "🌿 Git"),
        ("use download \"https://example.com/a.jar\"", "🔗 URL"),
        ("use file \"./a.txt\"", "🪛 a.txt ›"),
        ("use folder \"./overrides\"", "📂 ./overrides/*"),
    ] {
        let mut app = on_line(line);
        if !is_on_an_addon_page(&app) {
            keys(&mut app, "e");
        }
        let screen = render(&mut app, SIZE);
        let menu = menu_of(&screen);
        let heading = menu.iter().position(|row| row == "from");
        let shown = heading.and_then(|heading| menu.get(heading + 1));
        assert!(
            shown.is_some_and(|shown| shown.starts_with(source)),
            "{screen}"
        );

        click(&mut app, SIZE, source);
        assert_eq!(
            matches!(app.page(), Page::Project(_)),
            source.ends_with('›') && !line.starts_with("use file"),
            "{line}"
        );
    }
}

#[test]
fn a_line_with_a_part_missing_has_its_source_but_no_page() {
    let mut app = on_line("use modrinth");
    let screen = render(&mut app, SIZE);
    let menu = menu_of(&screen);
    assert!(menu.iter().any(|row| row == "🟢 Modrinth"), "{screen}");

    click(&mut app, SIZE, "🟢 Modrinth");
    assert!(!matches!(app.page(), Page::Project(_)));
}

#[test]
fn the_plain_icon_set_writes_the_source_once() {
    let mut app = with_icons(on_create(), IconSet::Plain);
    let screen = render(&mut app, SIZE);
    let menu = menu_of(&screen);
    let heading = menu.iter().position(|row| row == "from").unwrap();

    assert_eq!(menu[heading + 1], "Modrinth >", "{screen}");
}

#[test]
fn only_a_value_nobody_wrote_is_dim() {
    let mut app = on_line("use github \"a/b\" tag=\"v1\"");
    assert!(!is_dim(&mut app, SIZE, "v1"));
    assert!(is_dim(&mut app, SIZE, "not set"));
}

#[test]
fn which_server_buildtools_builds_is_picked_from_a_list() {
    let mut app = on_line("use buildtools");
    assert!(render(&mut app, (80, 24)).contains("software"));

    click(&mut app, (80, 24), "software");
    click(&mut app, (80, 24), "craftbukkit");

    assert!(changed_text(&app).contains("use buildtools craftbukkit"));
}
