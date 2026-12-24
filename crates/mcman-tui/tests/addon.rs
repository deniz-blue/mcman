mod common;

use common::*;
use mcman_tui::{App, Command, IconSet, Page};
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
        .filter(|line| !line.is_empty())
        .collect()
}

#[test]
fn a_mod_has_a_row_for_each_thing_that_is_yours() {
    let mut app = on_create();
    for size in [(80, 24), (50, 20)] {
        let screen = render(&mut app, size);

        assert_eq!(
            menu_of(&screen),
            [
                "source 🟢 Modrinth ›",
                "version 6.0.10 ›",
                "side both ›",
                "needed by Create: Aeronautics",
                "Move",
                "Remove",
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
    assert!(menu_of(&screen).contains(&"Remove".to_owned()), "{screen}");
    assert!(!menu_of(&screen).contains(&"Move".to_owned()), "{screen}");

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
        assert!(
            menu_of(&screen).contains(&"Move".to_owned()),
            "{name}: {screen}"
        );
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
fn the_side_changes_in_place() {
    let mut app = on_create();
    press(&mut app, &[KeyCode::Down, KeyCode::Enter]);
    assert!(is_on_an_addon_page(&app));
    assert!(changed_text(&app).contains("create version=\"6.0.10\" meta:side=client"));
    assert!(render(&mut app, SIZE).contains("client"));

    keys(&mut app, "s");
    assert!(changed_text(&app).contains("meta:side=server"));
    keys(&mut app, "s");
    assert!(
        app.document().changes().is_empty(),
        "both is left unwritten"
    );
}

#[test]
fn a_click_on_a_row_acts_on_it() {
    let mut app = on_create();
    render(&mut app, SIZE);
    click(&mut app, SIZE, "side");

    assert!(changed_text(&app).contains("meta:side=client"));
}

#[test]
fn the_move_row_moves_the_mod_and_stays_on_its_page() {
    let mut app = on_create();
    press(&mut app, &[KeyCode::End, KeyCode::Up, KeyCode::Enter]);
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
fn needed_by_opens_that_mod() {
    let mut app = on_create();
    press(&mut app, &[KeyCode::Down; 2]);
    press(&mut app, &[KeyCode::Enter]);
    let screen = render(&mut app, SIZE);
    assert!(screen.contains("› Create: Aeronautics"), "{screen}");
    assert!(!screen.contains("needed by"), "{screen}");

    press(&mut app, &[KeyCode::Esc]);
    assert!(render(&mut app, SIZE).contains("needed by"));
}

#[test]
fn removing_goes_back_to_the_tree() {
    for typed in [&[KeyCode::Char('d')][..], &[KeyCode::End, KeyCode::Enter]] {
        let mut app = on_create();
        press(&mut app, typed);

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
    assert!(screen.contains("🆙 1.3.0"), "{screen}");

    keys(&mut app, "u");
    assert_eq!(app.document().entries_to_resolve_again().len(), 1);
    let screen = render(&mut app, SIZE);
    assert!(menu_of(&screen)[1].starts_with("version 1.3.0"), "{screen}");
    assert!(screen.contains("🆙 1"), "and says so:\n{screen}");
}

#[test]
fn a_file_of_your_own_opens_on_its_from_row() {
    let mut app = on_line("use file \"./a.txt\"");
    let screen = render(&mut app, SIZE);
    assert_eq!(
        menu_of(&screen),
        [
            "source 🪛 file",
            "from a.txt ›",
            "side both ›",
            "path a.txt ›",
            "url not set ›",
            "overwrite yes ›",
            "Move",
            "Remove",
        ],
        "{screen}"
    );

    press(&mut app, &[KeyCode::Enter]);
    assert!(matches!(app.page(), Page::Preview(_)));
    press(&mut app, &[KeyCode::Esc]);
    assert!(is_on_an_addon_page(&app));
}

#[test]
fn overwrite_is_only_written_when_it_is_no() {
    let mut app = on_line("use file \"./a.txt\"");
    press(
        &mut app,
        &[KeyCode::End, KeyCode::Up, KeyCode::Up, KeyCode::Enter],
    );
    assert!(changed_text(&app).contains("meta:overwrite=#false"));

    press(&mut app, &[KeyCode::Enter]);
    assert!(app.document().changes().is_empty());
}

#[test]
fn the_rows_are_the_fields_of_that_kind_of_line() {
    for (line, parts) in [
        (
            "use github \"a/b\" tag=\"v1\"",
            &["source 🐙 GitHub ›", "tag v1", "asset not set"][..],
        ),
        (
            "use jenkins \"https://ci.example.com\" job=\"Vault\" build=\"129\"",
            &[
                "source 🤵 Jenkins",
                "build 129",
                "job Vault",
                "artifact not set",
            ],
        ),
        (
            "use download \"https://example.com/a.jar\"",
            &["source 🔗 URL", "path a.jar"],
        ),
        (
            "use hangar ViaVersion version=\"5\"",
            &["source 🛫 Hangar ›"],
        ),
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

    assert!(menu_of(&screen)[1].starts_with("tag latest"), "{screen}");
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
fn a_broken_line_says_what_is_wrong_and_can_be_removed() {
    let mut app = on_line("use nonsense thing");
    let screen = render(&mut app, SIZE);
    assert!(screen.contains("unknown source `nonsense`"), "{screen}");
    assert!(screen.contains("Remove"), "{screen}");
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
        |command| matches!(command, Command::ProjectPage(request) if request.project == "create")
    ));
    press(&mut app, &[KeyCode::Esc]);
    assert!(is_on_an_addon_page(&app));
}

#[test]
fn every_kind_of_line_says_where_it_is_from_first() {
    for (line, source) in [
        ("use modrinth create", "source 🟢 Modrinth ›"),
        ("use curseforge jei", "source 🔥 CurseForge ›"),
        ("use hangar ViaVersion", "source 🛫 Hangar ›"),
        ("use github \"a/b\"", "source 🐙 GitHub ›"),
        ("use maven group=\"a.b\" artifact=\"c\"", "source 🪶 Maven"),
        (
            "use jenkins \"https://ci.example.com\" job=\"Vault\"",
            "source 🤵 Jenkins",
        ),
        ("use papermc velocity", "source 📰 PaperMC"),
        ("use fabric", "source 🧵 Fabric"),
        ("use spigot", "source 🚰 Spigot"),
        ("use git \"https://example.com/a.git\"", "source 🌿 Git"),
        (
            "use download \"https://example.com/a.jar\"",
            "source 🔗 URL",
        ),
        ("use file \"./a.txt\"", "source 🪛 file"),
        ("use folder \"./overrides\"", "source 📂 folder"),
    ] {
        let mut app = on_line(line);
        if !is_on_an_addon_page(&app) {
            keys(&mut app, "e");
        }
        let screen = render(&mut app, SIZE);
        let menu = menu_of(&screen);
        let first = menu.iter().find(|row| row.starts_with("source "));
        assert_eq!(first.map(String::as_str), Some(source), "{screen}");
        assert!(!menu.iter().any(|row| row.ends_with(" page ›")), "{screen}");

        press(&mut app, &[KeyCode::Home, KeyCode::Enter]);
        let opens_a_page = source.ends_with('›');
        assert_eq!(
            matches!(app.page(), Page::Project(_)),
            opens_a_page,
            "{line}"
        );
    }
}

#[test]
fn a_line_with_a_part_missing_has_its_source_but_no_page() {
    let mut app = on_line("use modrinth");
    let screen = render(&mut app, SIZE);
    let menu = menu_of(&screen);
    assert!(
        menu.iter().any(|row| row == "source 🟢 Modrinth"),
        "{screen}"
    );

    press(&mut app, &[KeyCode::Home, KeyCode::Enter]);
    assert!(!matches!(app.page(), Page::Project(_)));
}

#[test]
fn the_plain_icon_set_writes_the_source_once() {
    let mut app = with_icons(on_create(), IconSet::Plain);
    let screen = render(&mut app, SIZE);

    assert_eq!(menu_of(&screen)[0], "source Modrinth >", "{screen}");
}
