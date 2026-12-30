mod common;

use std::{path::Path, sync::Arc};

use common::*;
use mcman_model::addons::{modrinth::ModrinthAddon, AddonSource};
use mcman_ops::editing::{
    describe::{AddonInfo, DescriptionKey, Descriptions},
    disk::DiskItem,
};
use mcman_tui::{App, Page, Painter, Reply};
use ratatui::{buffer::Buffer, crossterm::event::KeyCode, style::Style};

const WIDE: (u16, u16) = (150, 40);
const NARROW: (u16, u16) = (100, 30);

fn on_create() -> App {
    let mut app = manifest_app();
    looked_up(&mut app);
    click(&mut app, WIDE, "Create");

    app
}

fn panel_of(screen: &str) -> Vec<String> {
    screen
        .lines()
        .filter_map(|line| line.split_once('│'))
        .map(|(_, panel)| panel.trim_end_matches(['─', ' ']))
        .map(|panel| panel.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect()
}

fn style_in_the_box(app: &mut App, label: &str) -> Style {
    let (x, y) = place_of(app, WIDE, label);
    let position = (x + label.len() as u16 + 4, y);
    let buffer: Buffer = drawn(app, WIDE);

    buffer[position].style()
}

fn describe_create(app: &mut App) {
    let create = AddonSource::Modrinth(ModrinthAddon {
        id: "create".into(),
        version: Some("6.0.10".into()),
        channel: None,
        loader: None,
        files: Vec::new(),
    });
    let info = Arc::new(sodium_described());
    app.on_reply(Reply::Described(Descriptions::from([(
        DescriptionKey::of(&create),
        Some(info),
    )])));
}

fn sodium_described() -> AddonInfo {
    AddonInfo {
        title: "Sodium".to_owned(),
        summary: Some("A rendering engine".to_owned()),
        downloads: Some(1_200_000),
        ..AddonInfo::default()
    }
}

#[test]
fn the_panel_has_the_rows_of_the_page() {
    let mut app = on_create();

    let screen = render(&mut app, WIDE);

    assert_eq!(
        panel_of(&screen),
        [
            "🟢 Create",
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
    assert!(matches!(app.page(), Page::Tree));
}

#[test]
fn the_panel_follows_the_selected_row() {
    let mut app = on_create();

    click(&mut app, WIDE, "mods/");

    let screen = render(&mut app, WIDE);
    assert_eq!(
        panel_of(&screen)[..2],
        ["📂 mods/", "4 addons and 1 folder"],
        "{screen}"
    );
}

#[test]
fn the_panel_says_what_a_looked_up_addon_is() {
    let mut app = on_create();
    let sodium = AddonSource::Modrinth(ModrinthAddon {
        id: "sodium".into(),
        version: None,
        channel: None,
        loader: None,
        files: Vec::new(),
    });
    let info = Arc::new(sodium_described());
    app.on_reply(Reply::Described(Descriptions::from([(
        DescriptionKey::of(&sodium),
        Some(info),
    )])));

    click(&mut app, WIDE, "Sodium");

    let screen = render(&mut app, WIDE);
    assert_eq!(
        panel_of(&screen)[..3],
        ["🟢 Sodium", "A rendering engine", "1.2M downloads"],
        "{screen}"
    );
}

#[test]
fn a_row_is_selected_in_the_panel_only_while_it_is_focused() {
    let mut app = on_create();
    let unfocused = style_in_the_box(&mut app, "version");

    keys(&mut app, "e");

    assert_ne!(style_in_the_box(&mut app, "version"), unfocused);
}

#[test]
fn e_tab_and_right_go_into_the_panel_and_back_out() {
    let mut app = on_create();
    let ways = [
        (KeyCode::Char('e'), KeyCode::Esc),
        (KeyCode::Tab, KeyCode::Tab),
        (KeyCode::Right, KeyCode::Left),
    ];

    for (into, out) in ways {
        press(&mut app, &[into]);
        assert!(matches!(app.page(), Page::Entry(_)), "{into:?}");
        assert!(render(&mut app, WIDE).contains("iris"));

        press(&mut app, &[out]);
        assert!(matches!(app.page(), Page::Tree), "{out:?}");
    }
}

#[test]
fn a_narrow_window_opens_the_page_instead() {
    let mut app = on_create();
    assert!(panel_of(&render(&mut app, NARROW)).is_empty());

    keys(&mut app, "e");

    let screen = render(&mut app, NARROW);
    assert!(!screen.contains("iris"), "{screen}");
    assert!(screen.contains("needed by"), "{screen}");
}

#[test]
fn a_click_in_the_panel_works_on_its_row() {
    let mut app = on_create();

    click(&mut app, WIDE, "side");
    click(&mut app, WIDE, "client");

    assert!(changed_text(&app).contains("create version=\"6.0.10\" meta:side=client"));
}

#[test]
fn a_click_on_the_tree_leaves_the_panel() {
    let mut app = on_create();
    keys(&mut app, "e");

    click(&mut app, WIDE, "iris");

    assert!(matches!(app.page(), Page::Tree));
    assert_eq!(panel_of(&render(&mut app, WIDE))[0], "🟢 iris");
}

#[test]
fn a_folder_is_picked_beside_the_tree() {
    let mut app = on_create();
    keys(&mut app, "e");

    keys(&mut app, "m");

    let screen = render(&mut app, WIDE);
    assert!(matches!(app.page(), Page::Destination { .. }));
    assert!(screen.contains("iris"), "{screen}");
    assert_eq!(panel_of(&screen)[0], "🟢 Create", "{screen}");
}

#[test]
fn a_version_is_picked_beside_the_tree() {
    let mut app = on_create();
    keys(&mut app, "e");
    press(&mut app, &[KeyCode::Enter]);

    answer_project(&mut app, project_page());

    let screen = render(&mut app, WIDE);
    assert!(screen.contains("iris"), "{screen}");
    assert!(panel_of(&screen).concat().contains("6.0.11"), "{screen}");
}

#[test]
fn a_long_delete_row_wraps_in_the_panel() {
    let mut app = manifest_app();

    click(&mut app, (110, 40), "server");

    let screen = render(&mut app, (110, 40));
    let panel = panel_of(&screen).join(" ");
    assert!(
        panel.contains("Delete with 1 addon, 1 folder and 1 target"),
        "{screen}"
    );
}

#[test]
fn a_long_version_keeps_its_date_in_the_narrowest_panel() {
    let mut app = on_create();
    keys(&mut app, "e");
    press(&mut app, &[KeyCode::Enter]);
    let mut page = project_page();
    page.releases[0].dated.release.version_number = "mc1.21.1-0.8.15-neoforge".into();

    answer_project(&mut app, page);

    let screen = render(&mut app, (110, 40));
    let panel = panel_of(&screen).join(" ");
    assert!(
        panel.contains("mc1.21.1-0.8.15-neoforge 2026-04-21"),
        "{screen}"
    );
}

fn with_pictures(app: App) -> App {
    app.with_painter(Some(Painter::half_blocks((0, 0, 0))))
}

fn title_of_create_in(mut app: App) -> String {
    click(&mut app, WIDE, "create");
    let screen = render(&mut app, WIDE);
    assert!(!screen.contains('╭'), "{screen}");

    panel_of(&screen).remove(0)
}

#[test]
fn the_fields_of_the_panel_reach_its_right_edge() {
    let mut app = on_create();

    let (_, y) = place_of(&mut app, WIDE, "version");

    assert_eq!(drawn(&mut app, WIDE)[(WIDE.0 - 3, y)].symbol(), "▾");
}

#[test]
fn the_version_list_is_under_the_header_of_the_panel() {
    let mut app = with_pictures(on_create());
    describe_create(&mut app);
    let title = place_of(&mut app, WIDE, "A rendering engine");
    keys(&mut app, "e");
    press(&mut app, &[KeyCode::Enter]);

    answer_project(&mut app, project_page());

    assert_eq!(place_of(&mut app, WIDE, "A rendering engine"), title);
    let screen = render(&mut app, WIDE);
    let panel = panel_of(&screen).join(" ");
    assert!(panel.contains("6.0.11"), "{screen}");
    assert!(panel.contains("fixed a thing"), "{screen}");
    assert!(!panel.contains("About"), "{screen}");
    assert!(!panel.contains("simibubi"), "{screen}");
}

#[test]
fn the_logo_is_by_the_title_when_no_icon_is_coming() {
    let looked_up_now = with_pictures(manifest_app());
    let not_looked_up = with_pictures(manifest_app()).with_unasked_lookups(|_| false);
    let mut without_an_icon = with_pictures(manifest_app());
    looked_up(&mut without_an_icon);

    assert_eq!(title_of_create_in(looked_up_now), "create");
    assert_eq!(title_of_create_in(not_looked_up), "🟢 create");
    click(&mut without_an_icon, WIDE, "Create");
    let screen = render(&mut without_an_icon, WIDE);
    assert_eq!(panel_of(&screen)[0], "🟢 Create", "{screen}");
}

#[test]
fn going_into_the_panel_makes_room_for_the_icon_being_looked_up() {
    let mut app = with_pictures(manifest_app()).with_unasked_lookups(|_| false);
    click(&mut app, WIDE, "create");

    keys(&mut app, "e");

    let screen = render(&mut app, WIDE);
    assert_eq!(panel_of(&screen)[0], "create", "{screen}");
}

#[test]
fn a_file_in_a_copied_folder_says_where_it_is_and_how_big() {
    let manifest = "platform minecraft version=\"1.21.1\"\nuse folder \"./extras\"\n";
    let mut app = app_of(manifest, Path::new("/p/mcman.kdl"));
    click(&mut app, WIDE, "extras");
    press(&mut app, &[KeyCode::Esc, KeyCode::Right]);
    app.on_reply(Reply::Listed(
        "/p/extras".into(),
        Ok(vec![DiskItem {
            name: "here.txt".into(),
            path: "/p/extras/here.txt".into(),
            is_folder: false,
            size: 3,
        }]),
    ));

    click(&mut app, WIDE, "here.txt");
    let panel = panel_of(&render(&mut app, WIDE)).join("\n");
    assert!(panel.contains("on disk /p/extras/here.txt"), "{panel}");
    assert!(panel.contains("size 3 B"), "{panel}");
}
