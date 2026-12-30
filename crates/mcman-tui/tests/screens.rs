mod common;

use common::*;
use mcman_editing::lookup::{EntryKey, ProjectInfo, Projects};
use mcman_tui::{App, IconSet, Painter, Reply, Settings};
use ratatui::{
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
    style::Modifier,
};
use ratatui_image::picker::{Picker, ProtocolType};
use unicode_width::UnicodeWidthStr;

#[test]
fn a_local_addon_without_a_path_is_shown_as_written() {
    let mut app = app_of(
        "platform minecraft version=\"1.21.1\"\ndir mods {\n    use file\n    use folder\n}\n",
        std::path::Path::new("mcman.kdl"),
    );
    render(&mut app, (100, 30));
    press(&mut app, &[KeyCode::Enter]);

    let screen = render(&mut app, (100, 30));

    assert!(
        screen.contains("use file") && screen.contains("use folder"),
        "{screen}"
    );
    assert!(!screen.contains("./use"), "{screen}");
}

#[test]
fn the_tree_at_every_size_in_every_icon_set() {
    let expected = [
        (IconSet::Emoji, ["📂 mods/", "🧩 server", "🆙", "add"]),
        (
            IconSet::NerdFont,
            ["\u{f07c}\u{2002} mods/", "server", "add", "? keys"],
        ),
        (
            IconSet::Plain,
            ["v dir mods/", "group server", "new", "add"],
        ),
    ];

    for (icons, parts) in expected {
        for size in SIZES {
            let mut app = with_icons(manifest_app(), icons);
            looked_up(&mut app);
            let screen = render(&mut app, size);

            for part in ["neko-pack", "Create: Aeronautics"].iter().chain(&parts) {
                assert!(screen.contains(part), "{size:?} lacks {part}:\n{screen}");
            }
        }
    }
}

fn line_with<'a>(screen: &'a str, name: &str) -> &'a str {
    screen.lines().find(|line| line.contains(name)).unwrap()
}

#[test]
fn a_version_that_was_only_looked_up_is_dim_and_a_written_one_is_not() {
    let mut app = manifest_app();
    looked_up(&mut app);
    let size = (120, 40);

    assert!(is_dim(&mut app, size, "1.2.0"));
    assert!(is_dim(&mut app, size, "9.9.9"));
    assert!(!is_dim(&mut app, size, "6.0.10"));
    assert!(!is_dim(&mut app, size, "1.21.1"));
}

#[test]
fn a_packwiz_version_is_dim_unless_its_mod_is_pinned() {
    let metafile = |name: &str, pin: bool| {
        format!("name = \"{name}\"\nfilename = \"{name}.jar\"\npin = {pin}\n[download]\nurl = \"u\"\nhash-format = \"sha512\"\nhash = \"h\"\n[update.modrinth]\nmod-id = \"{name}\"\nversion = \"AbCdEfGh\"\n")
    };
    let (held, floating) = (metafile("held", true), metafile("floating", false));
    let mut app = packwiz_app_of(&[
        ("mods/held.pw.toml", held.as_str()),
        ("mods/floating.pw.toml", floating.as_str()),
    ]);
    looked_up(&mut app);
    keys(&mut app, "jl");
    let size = (80, 24);
    let screen = render(&mut app, size);
    let dim_on = |app: &mut App, name: &str| {
        let row = place_of(app, size, name).1;
        let line = screen.lines().nth(row.into()).unwrap();
        let before = &line[..line.find("1.0.0").unwrap()];
        let column = u16::try_from(before.width()).unwrap();

        drawn(app, size)[(column, row)]
            .modifier
            .contains(Modifier::DIM)
    };

    assert!(!dim_on(&mut app, "held"), "{screen}");
    assert!(dim_on(&mut app, "floating"), "{screen}");
}

#[test]
fn a_saved_images_icon_set_means_the_original_one() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("tui.toml");
    std::fs::write(&file, "icons = \"images\"\n").unwrap();

    let (settings, problem) = Settings::load(&file);

    assert_eq!(problem, None);
    assert_eq!(settings.icons, Some(IconSet::Original));
}

#[test]
fn drawn_icon_sets_are_offered_where_the_terminal_can_draw_them() {
    let offered = |mut app: App| {
        keys(&mut app, ",");
        press(&mut app, &[KeyCode::Enter]);

        render(&mut app, (80, 40))
    };
    let mut kitty = Picker::halfblocks();
    kitty.set_protocol_type(ProtocolType::Kitty);

    let drawn = offered(manifest_app().with_painter(Some(Painter::new(kitty, (0, 0, 0)))));
    let written = offered(manifest_app());

    assert!(drawn.contains("Original"), "{drawn}");
    assert!(drawn.contains("Stroke"), "{drawn}");
    assert!(written.contains("Nerd Font"), "{written}");
    assert!(!written.contains("Original"), "{written}");
    assert!(!written.contains("Stroke"), "{written}");
}

#[test]
fn only_keys_that_work_are_offered() {
    let mut app = packwiz_app();
    let folder = render(&mut app, (80, 24));
    assert!(folder.contains("▸ 📁 config/"), "{folder}");
    assert!(!folder.contains("delete"), "{folder}");

    keys(&mut app, "ljj");
    let file = render(&mut app, (80, 24));
    assert!(!file.contains("delete") && !file.contains("side"), "{file}");
}

#[test]
fn details_diff_side_and_help_at_every_size() {
    let mut app = manifest_app();
    looked_up(&mut app);
    keys(&mut app, "j");
    press(&mut app, &[KeyCode::Enter]);
    let addon = render(&mut app, (50, 20));
    for part in ["6.0.10", "Modrinth", "Move", "Delete"] {
        assert!(addon.contains(part), "lacks {part}:\n{addon}");
    }

    click(&mut app, (80, 24), "Modrinth");
    answer_project(&mut app, project_page());
    let page = render(&mut app, (80, 24));
    for part in [
        "Create",
        "Versions",
        "Welcome to Create.",
        "client optional",
    ] {
        assert!(page.contains(part), "lacks {part}:\n{page}");
    }
    assert!(!page.contains('<'), "{page}");

    press(&mut app, &[KeyCode::Esc]);
    press(&mut app, &[KeyCode::Esc]);
    keys(&mut app, "s");
    assert!(render(&mut app, (50, 20)).contains("inherit"));

    press(&mut app, &[KeyCode::Esc]);
    app.on_reply(plan("a\n", "b\n"));
    let diff = render(&mut app, (50, 20));
    assert!(
        diff.contains("-a") && diff.contains("+b") && diff.contains("ctrl+s save"),
        "{diff}"
    );

    keys(&mut app, "n?");
    assert!(render(&mut app, (50, 20)).contains("ctrl+p"));
}

#[test]
fn a_tiny_terminal_does_not_panic() {
    for icons in IconSet::ALL {
        for size in [(1, 1), (10, 3), (20, 5)] {
            let mut app = with_icons(manifest_app(), icons);
            for key in ["", "s", "a", ":", "?", "/", ",", "jdq"] {
                keys(&mut app, key);
                render(&mut app, size);
                press(&mut app, &[KeyCode::Esc]);
            }
        }
    }
}

#[test]
fn a_title_with_an_emoji_keeps_the_columns_straight() {
    let manifest = "platform minecraft version=\"1.21.1\"\ndir mods {\n\tuse modrinth \"Jade 🔍\" version=\"1.0\"\n\tuse modrinth plain version=\"1.0\"\n}\n";
    let mut app = app_of(manifest, "mcman.kdl".as_ref());

    let screen = render(&mut app, (80, 24));
    let column = |name: &str| {
        let line = line_with(&screen, name);

        line[..line.find("1.0").unwrap()].width()
    };
    assert_eq!(column("Jade"), column("plain"), "{screen}");
}

#[test]
fn a_long_message_wraps() {
    let mut app = manifest_app();
    let message = format!("{} the-end", "word ".repeat(30));
    app.on_reply(Reply::LookedUp(Err(message)));

    let screen = render(&mut app, (50, 20));
    assert!(screen.contains("the-end"), "{screen}");
}

#[test]
fn an_endless_message_leaves_the_keys_on_screen() {
    let mut app = manifest_app();
    let message = format!("https://example.com/{}", "%22".repeat(2_000));
    app.on_reply(Reply::LookedUp(Err(message)));

    let screen = render(&mut app, (80, 24));
    assert!(screen.contains("? keys"), "{screen}");
    assert!(screen.contains("🧩 server"), "{screen}");
}

#[test]
fn the_preview_scrolls_to_the_end_of_wrapped_lines() {
    let mut app = manifest_app();
    let long = format!("{}\n", "word ".repeat(40)).repeat(20);
    app.on_reply(plan("", &format!("{long}the-last-line\n")));
    for _ in 0..30 {
        press(&mut app, &[KeyCode::PageDown]);
        render(&mut app, (50, 20));
    }

    let screen = render(&mut app, (50, 20));
    assert!(screen.contains("the-last-line"), "{screen}");
}

#[test]
fn a_failed_task_leaves_the_edits_open() {
    let mut app = manifest_app();
    keys(&mut app, "jd");
    app.on_reply(Reply::Crashed("boom".into()));

    assert!(!app.has_quit());
    assert!(!app.document().changes().is_empty());
    assert!(render(&mut app, (80, 24)).contains("boom"));

    app.on_key(KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL));
    assert!(app.document().changes().is_empty());
}

#[test]
fn a_side_is_a_letter_after_the_name() {
    let manifest = "dir mods {\n\tuse modrinth sodium meta:side=client\n\tuse modrinth spark meta:side=server\n\tuse modrinth create meta:side=both\n}\n";
    for icons in IconSet::ALL {
        let folder = tempfile::tempdir().unwrap();
        let app = app_of(manifest, &folder.path().join("mcman.kdl"));
        let mut app = with_icons(app, icons);
        let screen = render(&mut app, (90, 20));
        let row = |name: &str| {
            let found = screen.lines().find(|line| line.contains(name));

            found
                .unwrap_or_else(|| panic!("{screen}"))
                .trim_end()
                .to_owned()
        };

        assert!(row("sodium").contains("sodium C"), "{screen}");
        assert!(row("spark").contains("spark S"), "{screen}");
        assert!(row("create").ends_with("create"), "{screen}");
    }
}

#[test]
fn a_word_for_an_icon_stays_apart_from_what_it_means() {
    let mut app = with_icons(manifest_app(), IconSet::Plain);
    keys(&mut app, "?");

    let screen = render(&mut app, (80, 40));
    assert!(
        screen.contains("overwrite overwrites on update"),
        "{screen}"
    );
}

#[test]
fn an_addon_no_version_matches_is_marked_and_says_why() {
    let manifest =
        "platform minecraft version=\"1.21.1\"\nplatform fabric\nuse modrinth incendium\n";
    let mut app = app_of(manifest, "mcman.kdl".as_ref());
    let entries = app.document().entries();
    let key = entries
        .iter()
        .find_map(|entry| EntryKey::of(entry, None))
        .expect("a Modrinth entry");
    let info = ProjectInfo {
        slug: "incendium".into(),
        project_id: "incendium".into(),
        version_number: None,
        latest_matching: None,
        why_no_version_matches: Some("no version matches `latest`".into()),
        newer: None,
        requires: Vec::new(),
    };
    app.on_reply(Reply::LookedUp(Ok(Projects::from([(key, info)]))));

    let tree = render(&mut app, (80, 24));
    let row = tree
        .lines()
        .find(|line| line.contains("incendium"))
        .expect("listed");
    assert!(row.contains('❌'), "{tree}");

    press(&mut app, &[KeyCode::End]);
    keys(&mut app, "e");
    let page = render(&mut app, (80, 24));
    assert!(page.contains("no version matches `latest`"), "{page}");
}
