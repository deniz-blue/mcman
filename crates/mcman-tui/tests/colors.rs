mod common;

use common::*;
use mcman_ops::editing::disk::FilePreview;
use mcman_tui::{App, Colors, IconSet, Page, Reply, Rgb};
use ratatui::{
    buffer::Buffer,
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
    style::{Color, Modifier},
};
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy)]
struct Theme {
    name: &'static str,
    foreground: Rgb,
    background: Rgb,
}

const THEMES: [Theme; 3] = [
    Theme {
        name: "her kitty theme",
        foreground: (0xe6, 0xe0, 0xe9),
        background: (0x14, 0x12, 0x18),
    },
    Theme {
        name: "kitty's default",
        foreground: (0xdd, 0xdd, 0xdd),
        background: (0, 0, 0),
    },
    Theme {
        name: "Catppuccin Latte",
        foreground: (0x4c, 0x4f, 0x69),
        background: (0xef, 0xf1, 0xf5),
    },
];

fn luminance((r, g, b): Rgb) -> f64 {
    let linear = |channel: u8| {
        let channel = f64::from(channel) / 255.0;

        if channel <= 0.04045 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    };

    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (a, b) = (luminance(a), luminance(b));

    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn behind_a_see_through_window((r, g, b): Rgb) -> Rgb {
    let dark = luminance((r, g, b)) < 0.18;
    let wallpaper = if dark { 255.0 } else { 0.0 };
    let mixed = |channel: u8| (f64::from(channel) * 0.9 + wallpaper * 0.1).round() as u8;

    (mixed(r), mixed(g), mixed(b))
}

fn resolved(color: Color, default: Rgb) -> Rgb {
    match color {
        Color::Reset => default,
        Color::Rgb(r, g, b) => (r, g, b),
        other => panic!("{other:?} is whatever the theme makes it"),
    }
}

fn check(buffer: &Buffer, theme: Theme, screen: &str) {
    for y in 0..buffer.area.height {
        for x in 0..buffer.area.width {
            let cell = &buffer[(x, y)];
            if cell.symbol().trim().is_empty() || cell.symbol().width() > 1 {
                continue;
            }
            let text = resolved(cell.fg, theme.foreground);
            let backgrounds = match cell.bg {
                Color::Reset => vec![
                    theme.background,
                    behind_a_see_through_window(theme.background),
                ],
                own => vec![resolved(own, theme.background)],
            };
            assert!(!cell.modifier.contains(Modifier::REVERSED));

            for under in backgrounds {
                let found = contrast(text, under);
                assert!(
                    found >= 4.5,
                    "{found:.2} for `{}` at {x},{y} on {screen}, {}",
                    cell.symbol(),
                    theme.name
                );
            }
        }
    }
}

fn page_screens(after: &impl Fn(&str) -> App) -> Vec<(String, App)> {
    let mut all = Vec::new();

    let mut addon = after("j");
    press(&mut addon, &[KeyCode::Enter]);
    all.push(("addon".to_owned(), addon));

    for (name, typed) in [
        ("project", &[][..]),
        ("project versions", &[KeyCode::Enter]),
        ("project links", &[KeyCode::Down, KeyCode::Enter]),
    ] {
        let mut project = after("j");
        open_mod_page(&mut project);
        answer_project(&mut project, project_page());
        press(&mut project, typed);
        all.push((name.to_owned(), project));
    }

    let mut choice = after(",");
    press(&mut choice, &[KeyCode::Enter]);
    all.push(("icon choice".to_owned(), choice));

    let mut pack = after("");
    press(&mut pack, &[KeyCode::Home, KeyCode::Char('e')]);
    all.push(("pack".to_owned(), pack));

    all
}

fn search_screens(after: &impl Fn(&str) -> App) -> Vec<(String, App)> {
    let mut all = Vec::new();

    let mut add = after("");
    search(&mut add, "x");
    answer_search(&mut add, vec![hit("first"), hit("second")]);
    all.push(("add".to_owned(), add));

    let mut confirm = after("");
    search(&mut confirm, "x");
    answer_search(&mut confirm, vec![hit("first")]);
    press(&mut confirm, &[KeyCode::Enter, KeyCode::Char('a')]);
    answer_plan(&mut confirm, Ok(addition()));
    all.push(("confirm".to_owned(), confirm));

    let mut destination = after("");
    search(&mut destination, "");
    destination.on_key(KeyEvent::new(KeyCode::Char('t'), KeyModifiers::CONTROL));
    all.push(("destination".to_owned(), destination));

    let mut problem = after("");
    search(&mut problem, "");
    problem.on_paste("https://hangar.papermc.io/a/b");
    all.push(("add problem".to_owned(), problem));

    all
}

fn message_screens(after: &impl Fn(&str) -> App) -> Vec<(String, App)> {
    let mut all = Vec::new();

    let mut diff = after("jdw");
    diff.on_reply(plan("a\nb\n", "a\nc\n"));
    assert!(matches!(diff.page(), Page::Diff { .. }));
    all.push(("diff".to_owned(), diff));

    let mut complaint = after("j");
    complaint.on_reply(Reply::Crashed("boom".into()));
    all.push(("error".to_owned(), complaint));

    all
}

fn screens(app: impl Fn() -> App) -> Vec<(String, App)> {
    let mut all = Vec::new();
    for row in 0..14 {
        let mut shown = app();
        press(&mut shown, &vec![KeyCode::Down; row]);
        all.push((format!("row {row}"), shown));
    }
    let after = |text: &str| {
        let mut shown = app();
        keys(&mut shown, text);
        shown
    };
    for (name, typed) in [
        ("side", "js"),
        ("help", "?"),
        ("settings", ","),
        ("filter", "/so"),
        ("after a removal", "jd"),
        ("quit question", "jdq"),
        ("moving", "jm"),
        ("marked", "j "),
    ] {
        all.push((name.to_owned(), after(typed)));
    }

    all.extend(page_screens(&after));
    all.extend(search_screens(&after));
    all.extend(message_screens(&after));

    all
}

#[test]
fn all_text_reads_at_four_and_a_half_to_one() {
    for theme in THEMES {
        for icons in IconSet::ALL {
            let build = || {
                let colors = Colors::on(theme.foreground, theme.background);
                let mut app = with_icons(manifest_app(), icons).with_colors(colors);
                looked_up(&mut app);
                app
            };
            for (name, mut app) in screens(build) {
                check(&drawn(&mut app, (100, 30)), theme, &name);
            }
        }
    }
}

#[test]
fn a_preview_reads_too() {
    let theme = THEMES[0];
    let colors = Colors::on(theme.foreground, theme.background);
    let manifest = "dir config {\n\tuse file \"./a.txt\"\n}\n";
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("a.txt"), "a = 1\n").unwrap();
    let mut app = app_of(manifest, &folder.path().join("mcman.kdl")).with_colors(colors);
    press(&mut app, &[KeyCode::Right, KeyCode::Down, KeyCode::Enter]);
    check(&drawn(&mut app, (80, 24)), theme, "a file of your own");
    click(&mut app, (80, 24), "a.txt ›");
    let Page::Preview(preview) = app.page() else {
        panic!("no preview")
    };
    let path = preview.path.clone();
    app.on_reply(Reply::Previewed(
        path,
        Ok(FilePreview::Text {
            text: "a = 1\n".into(),
            is_cut: true,
        }),
    ));

    check(&drawn(&mut app, (80, 24)), theme, "preview");
}

#[test]
fn a_selected_row_is_one_background_from_edge_to_edge() {
    let theme = THEMES[0];
    let colors = Colors::on(theme.foreground, theme.background);
    let mut app = manifest_app().with_colors(colors);
    looked_up(&mut app);
    press(&mut app, &[KeyCode::Down]);

    let buffer = drawn(&mut app, (100, 30));
    let y = place_of(&mut app, (100, 30), "Create ").1;
    let mut backgrounds = std::collections::HashSet::new();
    let mut x = 2;
    while x < 98 {
        backgrounds.insert(buffer[(x, y)].bg);
        x += buffer[(x, y)].symbol().width().max(1) as u16;
    }
    assert_eq!(backgrounds.len(), 1, "{backgrounds:?}");
    assert!(!backgrounds.contains(&Color::Reset));
}
