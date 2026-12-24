mod common;

use common::*;
use mcman_tui::{App, Page, SortOrder};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

const SIZE: (u16, u16) = (100, 30);

fn control(app: &mut App, key: char) {
    app.on_key(KeyEvent::new(KeyCode::Char(key), KeyModifiers::CONTROL));
}

fn without_asking(app: &mut App) {
    app.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT));
}

fn breadcrumbs(app: &mut App, size: (u16, u16)) -> String {
    render(app, size)
        .lines()
        .next()
        .unwrap_or_default()
        .to_owned()
}

#[test]
fn the_pack_is_the_title_line_and_not_a_row() {
    for app in [manifest_app(), packwiz_app()] {
        let mut app = app;
        let screen = render(&mut app, SIZE);
        assert!(screen.lines().next().unwrap().contains("📋 "), "{screen}");
        assert!(
            !screen.lines().skip(1).any(|line| line.contains('📋')),
            "{screen}"
        );
    }
}

#[test]
fn a_packwiz_pack_page_says_what_it_is_for() {
    let mut app = packwiz_app();
    press(&mut app, &[KeyCode::Home, KeyCode::Char('e')]);

    assert!(matches!(app.page(), Page::Entry(_)));
    let screen = render(&mut app, SIZE);
    assert!(
        screen.contains("minecraft   🟩 1.21.1") && screen.contains("loader      neoforge"),
        "{screen}"
    );
}

#[test]
fn the_pack_page_names_the_pack_and_its_version() {
    let mut app = manifest_app();
    press(&mut app, &[KeyCode::Home, KeyCode::Char('e')]);

    let screen = render(&mut app, SIZE);
    for wanted in ["name", "neko-pack", "version", "author", "description"] {
        assert!(screen.contains(wanted), "{wanted}: {screen}");
    }
    press(&mut app, &[KeyCode::Down, KeyCode::Enter]);
    keys(&mut app, "2.0");
    press(&mut app, &[KeyCode::Enter]);

    assert!(changed_text(&app).contains("meta name=\"neko-pack\" version=\"2.0\""));
}

#[test]
fn adding_on_the_pack_row_adds_at_the_root() {
    let mut app = app_of(
        "platform minecraft version=\"1.21.1\"\nplatform neoforge\nmeta name=\"p\"\ndir config {\n}\n",
        "mcman.kdl".as_ref(),
    );
    press(&mut app, &[KeyCode::Home]);
    add_from_search(&mut app);

    let text = changed_text(&app);
    assert!(
        text.ends_with(
            "dir config {\n}\ndir mods {\n\tuse modrinth appleskin version=AbCdEfGh\n}\n"
        ),
        "{text}"
    );
}

#[test]
fn an_entry_moved_onto_the_pack_row_moves_to_the_root() {
    let mut app = manifest_app();
    keys(&mut app, "jm");
    press(&mut app, &[KeyCode::Home, KeyCode::Enter]);

    let text = changed_text(&app);
    assert!(
        text.ends_with("}\nuse modrinth create version=\"6.0.10\"\n"),
        "{text}"
    );
}

#[test]
fn backspace_goes_back_and_the_row_is_the_same() {
    let mut app = manifest_app();
    keys(&mut app, "jj");
    for open in [",", "?"] {
        keys(&mut app, open);
        assert!(!matches!(app.page(), Page::Tree), "{open}");
        press(&mut app, &[KeyCode::Backspace]);
        assert!(matches!(app.page(), Page::Tree), "{open}");
    }
    keys(&mut app, "s");
    assert!(render(&mut app, SIZE).contains("inherit"));
    press(&mut app, &[KeyCode::Backspace]);
    assert!(!render(&mut app, SIZE).contains("inherit"));
    press(&mut app, &[KeyCode::Enter, KeyCode::Backspace]);
    keys(&mut app, "d");

    let text = changed_text(&app);
    assert!(!text.contains("create-aeronautics"), "{text}");
    assert!(text.contains("modrinth create version"), "{text}");
}

#[test]
fn backspace_in_the_search_field_deletes_before_it_goes_back() {
    let mut app = manifest_app();
    search(&mut app, "ab");
    press(&mut app, &[KeyCode::Backspace, KeyCode::Backspace]);
    let Page::Add(add) = app.page() else {
        panic!("still adding")
    };
    assert_eq!(add.input.value(), "");

    press(&mut app, &[KeyCode::Backspace]);
    assert!(matches!(app.page(), Page::AddMenu(_)));
}

#[test]
fn a_result_opens_a_page_that_says_what_would_be_added() {
    let mut app = manifest_app();
    search(&mut app, "x");
    answer_search(&mut app, vec![hit("appleskin")]);
    press(&mut app, &[KeyCode::Enter, KeyCode::Char('a')]);
    let mut planned = addition();
    planned.addons.push(modrinth_addon("library", "mods"));
    answer_plan(&mut app, Ok(planned));

    let screen = render(&mut app, SIZE);
    for part in [
        "📦 appleskin",
        "a mod",
        "version  3.0",
        "with     📦 library",
        "into",
        "📂 mods/",
        "side",
        "both",
        "  Add\n",
    ] {
        assert!(screen.contains(part), "lacks {part}:\n{screen}");
    }
    assert!(app.document().changes().is_empty());

    press(&mut app, &[KeyCode::Enter]);
    assert!(matches!(app.page(), Page::Project(_)));
    let text = changed_text(&app);
    assert!(
        text.contains("modrinth appleskin") && text.contains("modrinth library"),
        "{text}"
    );
}

#[test]
fn enter_before_the_plan_arrives_adds_when_it_does() {
    let mut app = manifest_app();
    search(&mut app, "x");
    answer_search(&mut app, vec![hit("appleskin")]);
    press(
        &mut app,
        &[KeyCode::Enter, KeyCode::Char('a'), KeyCode::Enter],
    );
    assert!(app.document().changes().is_empty());

    answer_plan(&mut app, Ok(addition()));
    assert!(changed_text(&app).contains("modrinth appleskin"));
}

#[test]
fn a_plan_that_fails_has_no_add_button() {
    let mut app = manifest_app();
    search(&mut app, "x");
    answer_search(&mut app, vec![hit("appleskin")]);
    press(&mut app, &[KeyCode::Enter, KeyCode::Char('a')]);
    answer_plan(&mut app, Err("it has no version for this pack".into()));

    let screen = render(&mut app, SIZE);
    assert!(screen.contains("no version for this pack"), "{screen}");
    assert!(!screen.contains("  Add\n"), "{screen}");
    press(&mut app, &[KeyCode::Enter]);
    assert!(app.document().changes().is_empty());
}

#[test]
fn the_side_picked_before_adding_is_the_side_added() {
    let mut app = manifest_app();
    search(&mut app, "x");
    answer_search(&mut app, vec![hit("appleskin")]);
    press(&mut app, &[KeyCode::Enter, KeyCode::Char('a')]);
    answer_plan(&mut app, Ok(addition()));
    press(&mut app, &[KeyCode::Up, KeyCode::Enter]);
    assert!(matches!(app.page(), Page::Confirm(_)));
    assert!(render(&mut app, SIZE).contains("inherit"));
    click(&mut app, SIZE, "server");
    press(&mut app, &[KeyCode::Down, KeyCode::Enter]);

    let text = changed_text(&app);
    assert!(
        text.contains("appleskin version=AbCdEfGh meta:side=server"),
        "{text}"
    );
}

#[test]
fn several_can_be_added_without_opening_them() {
    let mut app = manifest_app();
    search(&mut app, "x");
    answer_search(&mut app, vec![hit("appleskin"), hit("jade")]);

    without_asking(&mut app);
    answer_plan(&mut app, Ok(addition()));
    assert!(matches!(app.page(), Page::Add(_)));
    let screen = render(&mut app, SIZE);
    let line = |name: &str| screen.lines().find(|line| line.contains(name)).unwrap();
    assert!(line(" appleskin ").ends_with('✅'), "{screen}");
    assert!(line(" jade").ends_with('➕'), "{screen}");

    click(&mut app, SIZE, "jade");
    assert!(matches!(app.page(), Page::Project(_)));
}

#[test]
fn the_destination_is_in_the_breadcrumbs_and_can_be_changed_there() {
    let mut app = manifest_app();
    search(&mut app, "");
    assert!(breadcrumbs(&mut app, SIZE).contains("📋 neko-pack › 📂 mods › 🟢 Modrinth"));

    click(&mut app, SIZE, "📂 mods");
    assert!(matches!(app.page(), Page::Destination { .. }));
    click(&mut app, SIZE, "📂 config/");
    assert!(breadcrumbs(&mut app, SIZE).contains("📂 config › 🟢 Modrinth"));

    keys(&mut app, "x");
    choose_first_hit(&mut app, addition());
    let text = changed_text(&app);
    assert!(
        text.contains("./luckperms.conf\"\n\tuse modrinth appleskin"),
        "{text}"
    );
}

#[test]
fn a_destination_changed_before_adding_plans_again() {
    let mut app = manifest_app();
    search(&mut app, "x");
    answer_search(&mut app, vec![hit("appleskin")]);
    press(&mut app, &[KeyCode::Enter, KeyCode::Char('a')]);
    answer_plan(&mut app, Ok(addition()));
    control(&mut app, 't');
    assert!(matches!(app.page(), Page::Confirm(_)));

    press(&mut app, &[KeyCode::Up, KeyCode::Up, KeyCode::Enter]);
    assert!(matches!(app.page(), Page::Destination { .. }));
    click(&mut app, SIZE, "server");
    answer_plan(&mut app, Ok(addition()));
    press(&mut app, &[KeyCode::Down, KeyCode::Down, KeyCode::Enter]);

    let text = changed_text(&app);
    assert!(
        text.contains("use modrinth spark\n\t\tuse modrinth appleskin"),
        "{text}"
    );
}

#[test]
fn a_pasted_link_opens_its_page() {
    let mut app = manifest_app();
    search(&mut app, "");
    app.on_paste("https://modrinth.com/mod/appleskin");
    answer_search(&mut app, vec![hit("appleskin")]);

    assert!(matches!(app.page(), Page::Project(_)));
    press(&mut app, &[KeyCode::Esc]);
    assert!(matches!(app.page(), Page::Add(_)));
}

#[test]
fn a_narrow_terminal_drops_the_middle_of_the_breadcrumbs() {
    let mut app = manifest_app();
    search(&mut app, "x");
    answer_search(&mut app, vec![hit("a-rather-long-name")]);
    press(&mut app, &[KeyCode::Enter]);

    let crumbs = breadcrumbs(&mut app, (44, 20));
    assert!(
        crumbs.contains("📋") && crumbs.contains("…") && crumbs.contains("a-rather-long-name"),
        "{crumbs}"
    );
    assert!(!crumbs.contains("➕"), "{crumbs}");
}

#[test]
fn a_two_way_setting_changes_in_place_and_others_open_a_page() {
    let mut app = manifest_app();
    keys(&mut app, ",jj");
    press(&mut app, &[KeyCode::Right]);
    keys(&mut app, "j");
    press(&mut app, &[KeyCode::Enter]);
    assert!(matches!(app.page(), Page::Settings { .. }));
    assert_eq!(app.settings().sort, SortOrder::Name);

    keys(&mut app, "j");
    press(&mut app, &[KeyCode::Enter]);
    assert!(matches!(app.page(), Page::Choice { .. }));
    let screen = render(&mut app, SIZE);
    assert!(
        screen.contains("CurseForge") && screen.contains("GitHub"),
        "{screen}"
    );

    let mut app = manifest_app();
    keys(&mut app, ",");
    let screen = render(&mut app, (80, 24));
    for part in [
        "Display",
        "Behaviour",
        "icons",
        "Emoji",
        "as written",
        "mouse",
    ] {
        let is_absent = part == "as written";
        assert_eq!(!screen.contains(part), is_absent, "{part}:\n{screen}");
    }
    let row_of = |wanted: &str| screen.lines().find(|line| line.contains(wanted)).unwrap();
    assert!(row_of("Emoji").trim_end().ends_with('›'), "{screen}");
    assert!(!row_of("mouse").contains('›'), "{screen}");
}

#[test]
fn an_addon_is_a_box_with_where_it_comes_from_beside_it() {
    let mut app = manifest_app();
    looked_up(&mut app);
    let screen = render(&mut app, (120, 40));
    assert!(screen.contains("📦 🟢 Create"), "{screen}");
    assert!(!screen.contains("modrinth"), "{screen}");
}
