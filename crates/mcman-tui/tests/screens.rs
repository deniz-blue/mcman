use std::{collections::BTreeMap, time::Instant};

use mcman_api::modrinth::{ModrinthProjectId, ModrinthSearchHit};
use mcman_edit::{
    kdl::KdlPack,
    packwiz::{PackwizContents, PackwizFolderPack, PackwizIgnore},
    Entry, FileChange, NewAddon, PackDocument, Release,
};
use mcman_ops::editing::{
    Addition, EntryKey, LockedVersions, OpenPack, PackFile, ProjectInfo, Projects, SavePlan,
};
use mcman_tui::{draw, App, Command, Mode, Reply};
use mcman_types::Side;
use ratatui::{
    backend::TestBackend,
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
    Terminal,
};

const SIZES: [(u16, u16); 3] = [(80, 24), (120, 40), (50, 20)];

const MANIFEST: &str = r#"platform minecraft version="1.21.1"
platform neoforge
meta name="neko-pack"

dir mods {
	use modrinth create version="6.0.10"
	use modrinth create-aeronautics
	dir "." meta:side=client {
		use modrinth sodium
		use modrinth iris
	}
}

dir config {
	use file "./luckperms.conf"
}

group server {
	target server path="./server" type=server
	dir mods {
		use modrinth spark
	}
}
"#;

fn manifest_app() -> App {
    let document = KdlPack::parse("mcman.kdl".into(), "test".into(), MANIFEST.into()).unwrap();

    app(PackFile::Manifest("mcman.kdl".into()), Box::new(document))
}

fn packwiz_app() -> App {
    let pack = "name = \"denizsmp\"\npack-format = \"packwiz:1.1.0\"\n[index]\nfile = \"index.toml\"\nhash-format = \"sha256\"\nhash = \"0\"\n[versions]\nminecraft = \"1.21.1\"\nneoforge = \"21.1.249\"\n";
    let create = "name = \"Create\"\nfilename = \"create.jar\"\n[download]\nurl = \"u\"\nhash-format = \"sha512\"\nhash = \"h\"\n";
    let files = [
        ("pack.toml", PackwizContents::Text(pack.into())),
        (
            "index.toml",
            PackwizContents::Text("hash-format = \"sha256\"\n".into()),
        ),
        ("mods/create.pw.toml", PackwizContents::Text(create.into())),
        ("config/a.toml", PackwizContents::Sha256("aa".into())),
    ];
    let files = BTreeMap::from(files.map(|(path, contents)| (path.to_owned(), contents)));
    let document = PackwizFolderPack::new("/p".into(), PackwizIgnore::new(""), files).unwrap();

    app(PackFile::Packwiz("/p/pack.toml".into()), Box::new(document))
}

fn app(file: PackFile, document: Box<dyn PackDocument>) -> App {
    App::new(OpenPack {
        file,
        document,
        locked: LockedVersions::default(),
    })
}

fn press(app: &mut App, codes: &[KeyCode]) {
    for code in codes {
        app.on_key(KeyEvent::from(*code));
    }
}

fn keys(app: &mut App, text: &str) {
    let codes: Vec<KeyCode> = text.chars().map(KeyCode::Char).collect();
    press(app, &codes);
}

fn render(app: &mut App, (width, height): (u16, u16)) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| draw(frame, app)).unwrap();
    let buffer = terminal.backend().buffer();
    let text: String = (0..height)
        .map(|y| {
            let line: String = (0..width).map(|x| buffer[(x, y)].symbol()).collect();
            format!("{}\n", line.trim_end())
        })
        .collect();

    if std::env::var_os("SHOW_SCREENS").is_some() {
        println!("--- {width}x{height}\n{text}");
    }

    text
}

fn newer(number: &str) -> Release {
    Release {
        version_id: "new".into(),
        version_number: number.into(),
        file_name: "f.jar".into(),
        url: "u".into(),
        sha512: "s".into(),
    }
}

fn looked_up(app: &mut App) {
    fn collect(entries: &[Entry], projects: &mut Projects) {
        for entry in entries {
            if let Some(key) = EntryKey::of(entry) {
                let (title, version, update) = match entry.name.as_str() {
                    "create" => ("Create", "6.0.10", None),
                    "create-aeronautics" => ("Create: Aeronautics", "1.2.0", Some("1.3.0")),
                    name => (name, "1.0.0", None),
                };
                projects.insert(
                    key,
                    ProjectInfo {
                        title: title.into(),
                        slug: entry.name.clone(),
                        project_id: entry.name.clone(),
                        version_number: Some(version.into()),
                        newer: update.map(newer),
                        requires: match title {
                            "Create: Aeronautics" => vec!["create".into()],
                            _ => Vec::new(),
                        },
                    },
                );
            }
            collect(&entry.children, projects);
        }
    }
    let mut projects = Projects::new();
    collect(&app.document().entries(), &mut projects);
    app.on_reply(Reply::LookedUp(Ok(projects)));
}

#[test]
fn the_tree_at_every_size() {
    for size in SIZES {
        let mut app = manifest_app();
        looked_up(&mut app);
        let screen = render(&mut app, size);

        for part in [
            "neko-pack",
            "1.21.1 · neoforge",
            "▾ mods",
            "Create: Aeronautics",
            "↑",
            "client",
            "group server",
            "a add",
            "q quit",
        ] {
            assert!(screen.contains(part), "{size:?} lacks {part}:\n{screen}");
        }
    }
}

#[test]
fn only_keys_that_work_are_offered() {
    let mut app = packwiz_app();
    let folder = render(&mut app, (80, 24));
    assert!(folder.contains("▸ config"), "{folder}");
    assert!(!folder.contains("d remove"), "{folder}");

    keys(&mut app, "ljj");
    let file = render(&mut app, (80, 24));
    assert!(
        !file.contains("d remove") && !file.contains("s side"),
        "{file}"
    );
}

#[test]
fn an_edit_is_marked_and_undone() {
    let mut app = manifest_app();
    keys(&mut app, "jd");
    assert!(!app.document().changes().is_empty());
    assert!(render(&mut app, (80, 24)).contains("●"));

    app.on_key(KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL));
    assert!(app.document().changes().is_empty());
}

#[test]
fn moving_puts_the_entry_into_the_folder_under_the_cursor() {
    let mut app = manifest_app();
    keys(&mut app, "jm");
    assert!(render(&mut app, (80, 24)).contains("put down"));

    keys(&mut app, "jjjjj");
    press(&mut app, &[KeyCode::Enter]);
    let text = app.document().changes()[0].after.clone().unwrap();
    assert!(
        text.contains("./luckperms.conf\"\n\tuse modrinth create version=\"6.0.10\"\n"),
        "{text}"
    );
}

#[test]
fn quitting_with_changes_asks() {
    let mut app = manifest_app();
    keys(&mut app, "jdq");
    assert!(!app.has_quit());
    assert!(render(&mut app, (50, 20)).contains("quit without saving?"));

    keys(&mut app, "y");
    assert!(app.has_quit());
}

#[test]
fn search_waits_for_a_pause_and_shows_results() {
    let mut app = manifest_app();
    app.take_commands(Instant::now());
    keys(&mut app, "aio");
    assert!(app.take_commands(Instant::now()).is_empty());

    let later = Instant::now() + std::time::Duration::from_secs(1);
    let sent = app.take_commands(later);
    let [Command::Search {
        generation, text, ..
    }] = sent.as_slice()
    else {
        panic!("one search")
    };
    assert_eq!(text, "io");
    let hit = ModrinthSearchHit {
        project_id: ModrinthProjectId("x".into()),
        slug: "iris".into(),
        title: "Iris Shaders".into(),
        description: "shaders".into(),
        downloads: 1_200_000,
    };
    app.on_reply(Reply::Found(*generation, Ok(vec![hit])));

    for size in SIZES {
        let screen = render(&mut app, size);
        assert!(
            screen.contains("into mods") && screen.contains("Iris Shaders  1.2M"),
            "{screen}"
        );
    }
}

#[test]
fn details_diff_side_and_help_at_every_size() {
    let mut app = manifest_app();
    looked_up(&mut app);
    keys(&mut app, "j");
    press(&mut app, &[KeyCode::Enter]);
    let details = render(&mut app, (80, 24));
    assert!(
        details.contains("https://modrinth.com/project/create"),
        "{details}"
    );
    assert!(
        details.contains("needed by") && details.contains("Create: Aeronautics"),
        "{details}"
    );

    press(&mut app, &[KeyCode::Esc]);
    keys(&mut app, "s");
    assert!(render(&mut app, (50, 20)).contains("inherit"));

    press(&mut app, &[KeyCode::Esc]);
    app.on_reply(Reply::SavePlanned(Ok(SavePlan {
        changes: vec![FileChange {
            path: "mcman.kdl".into(),
            before: Some("a\n".into()),
            after: Some("b\n".into()),
        }],
        lock_problem: None,
    })));
    let diff = render(&mut app, (50, 20));
    assert!(
        diff.contains("-a") && diff.contains("+b") && diff.contains("y save"),
        "{diff}"
    );
    assert!(matches!(app.mode(), Mode::Diff { .. }));

    keys(&mut app, "n?");
    assert!(render(&mut app, (50, 20)).contains("ctrl+z"));
}

#[test]
fn a_tiny_terminal_does_not_panic() {
    for size in [(1, 1), (10, 3), (20, 5)] {
        let mut app = manifest_app();
        for key in ["", "s", "a", "?", "/", "jdq"] {
            keys(&mut app, key);
            render(&mut app, size);
            press(&mut app, &[KeyCode::Esc]);
        }
    }
}

fn undo(app: &mut App) {
    app.on_key(KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL));
}

fn changed_then_undone(app: &mut App, edit: impl FnOnce(&mut App)) {
    let before = app.document().entries();
    edit(app);
    let document = app.document();
    assert!(!document.changes().is_empty() || !document.entries_to_resolve_again().is_empty());

    undo(app);
    assert!(app.document().changes().is_empty());
    assert!(app.document().entries_to_resolve_again().is_empty());
    assert_eq!(app.document().entries(), before);
}

fn addition() -> Addition {
    Addition {
        addons: vec![NewAddon {
            project_id: "P".into(),
            slug: "appleskin".into(),
            title: "AppleSkin".into(),
            side: Some(Side::Both),
            folder: "mods",
            loader: None,
            channel: None,
            release: newer("3.0"),
        }],
        unavailable: Vec::new(),
    }
}

fn add_from_search(app: &mut App) {
    app.take_commands(Instant::now());
    keys(app, "ax");
    choose_first_hit(app, addition());
}

fn choose_first_hit(app: &mut App, found: Addition) {
    let later = Instant::now() + std::time::Duration::from_secs(1);
    let sent = app.take_commands(later);
    let Some(Command::Search { generation, .. }) = sent.last() else {
        panic!("a search")
    };
    let hit = ModrinthSearchHit {
        project_id: ModrinthProjectId("P".into()),
        slug: "appleskin".into(),
        title: "AppleSkin".into(),
        description: String::new(),
        downloads: 1,
    };
    app.on_reply(Reply::Found(*generation, Ok(vec![hit])));
    press(app, &[KeyCode::Enter]);
    app.on_reply(Reply::Planned(Ok(found)));
}

#[test]
fn every_edit_on_a_manifest_can_be_undone() {
    let mut app = manifest_app();
    looked_up(&mut app);

    changed_then_undone(&mut app, add_from_search);
    keys(&mut app, "j");
    changed_then_undone(&mut app, |app| keys(app, "d"));
    changed_then_undone(&mut app, |app| {
        keys(app, "mjjjjjj");
        press(app, &[KeyCode::Enter]);
    });
    press(&mut app, &[KeyCode::Home]);
    keys(&mut app, "j");
    changed_then_undone(&mut app, |app| {
        keys(app, "sj");
        press(app, &[KeyCode::Enter]);
    });
    keys(&mut app, "j");
    changed_then_undone(&mut app, |app| keys(app, "u"));
}

#[test]
fn every_edit_on_a_packwiz_pack_can_be_undone() {
    let mut app = packwiz_app();
    changed_then_undone(&mut app, add_from_search);

    let mut app = packwiz_app();
    keys(&mut app, "jj");
    changed_then_undone(&mut app, |app| keys(app, "d"));
    changed_then_undone(&mut app, |app| {
        keys(app, "mkk");
        press(app, &[KeyCode::Enter]);
    });
    let mut app = packwiz_app();
    keys(&mut app, "jj");
    changed_then_undone(&mut app, |app| {
        keys(app, "sk");
        press(app, &[KeyCode::Enter]);
    });
}

fn text(app: &App) -> String {
    app.document().changes()[0].after.clone().unwrap()
}

fn plan(before: &str, after: &str) -> Reply {
    Reply::SavePlanned(Ok(SavePlan {
        changes: vec![FileChange {
            path: "mcman.kdl".into(),
            before: Some(before.into()),
            after: Some(after.into()),
        }],
        lock_problem: None,
    }))
}

#[test]
fn a_mark_never_lands_on_another_entry() {
    let mut app = manifest_app();
    keys(&mut app, "jj kk");
    add_from_search(&mut app);
    press(&mut app, &[KeyCode::Home]);
    keys(&mut app, "jd");

    let text = text(&app);
    assert!(text.contains("appleskin") && text.contains("create-aeronautics"));
    assert!(!text.contains("modrinth create version"), "{text}");
}

#[test]
fn a_folded_folder_stays_folded_when_the_lines_above_go() {
    let mut app = manifest_app();
    keys(&mut app, "jjj");
    press(&mut app, &[KeyCode::Enter]);
    press(&mut app, &[KeyCode::Home]);
    keys(&mut app, "jd");

    let screen = render(&mut app, (80, 24));
    assert!(screen.contains("▸ ."), "{screen}");
}

#[test]
fn nothing_interrupts_a_save() {
    let mut app = manifest_app();
    keys(&mut app, "jdw");
    app.on_reply(plan("a\n", "b\n"));
    keys(&mut app, "yq");
    app.on_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));

    assert!(!app.has_quit());
    assert!(matches!(app.mode(), Mode::Tree));
}

#[test]
fn the_quit_question_is_not_replaced_by_the_preview() {
    let mut app = manifest_app();
    keys(&mut app, "jdwq");
    app.on_reply(plan("a\n", "b\n"));

    assert!(matches!(app.mode(), Mode::ConfirmQuit));
}

#[test]
fn a_failed_task_leaves_the_edits_open() {
    let mut app = manifest_app();
    keys(&mut app, "jd");
    app.on_reply(Reply::Crashed("boom".into()));

    assert!(!app.has_quit());
    assert!(!app.document().changes().is_empty());
    assert!(render(&mut app, (80, 24)).contains("boom"));
}

#[test]
fn a_metafile_without_a_side_starts_on_both() {
    let mut app = packwiz_app();
    keys(&mut app, "jjs");
    press(&mut app, &[KeyCode::Enter]);

    let changed = app.document().changes();
    let metafile = changed[0].after.clone().unwrap();
    assert!(metafile.contains("side = \"both\""), "{metafile}");
}

#[test]
fn choosing_what_is_already_set_is_not_an_edit() {
    let mut app = manifest_app();
    keys(&mut app, "js");
    press(&mut app, &[KeyCode::Enter]);

    let screen = render(&mut app, (80, 24));
    assert!(!screen.contains("^z undo"), "{screen}");
}

#[test]
fn escape_without_a_filter_keeps_the_cursor() {
    let mut app = manifest_app();
    keys(&mut app, "jj");
    press(&mut app, &[KeyCode::Esc]);
    keys(&mut app, "d");

    let text = text(&app);
    assert!(text.contains("modrinth create version"), "{text}");
    assert!(!text.contains("create-aeronautics"), "{text}");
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
    assert!(screen.contains("q quit"), "{screen}");
    assert!(screen.contains("group server"), "{screen}");
}

#[test]
fn a_long_search_shows_what_is_being_typed() {
    let mut app = manifest_app();
    keys(&mut app, "a");
    keys(&mut app, &format!("{}typed-last", "x".repeat(80)));

    let screen = render(&mut app, (50, 20));
    assert!(screen.contains("typed-last"), "{screen}");
}

#[test]
fn a_dot_folder_searches_what_its_parent_holds() {
    let manifest = "dir resourcepacks {\n\tdir \".\" meta:side=client {\n\t}\n}\n";
    let document = KdlPack::parse("mcman.kdl".into(), "test".into(), manifest.into()).unwrap();
    let mut app = app(PackFile::Manifest("mcman.kdl".into()), Box::new(document));
    keys(&mut app, "lja");

    let screen = render(&mut app, (80, 24));
    assert!(screen.contains("Modrinth resourcepacks"), "{screen}");
}

fn added_paths(app: &App) -> Vec<String> {
    app.document()
        .changes()
        .into_iter()
        .filter(|change| change.before.is_none())
        .map(|change| change.path.display().to_string())
        .collect()
}

#[test]
fn adding_from_config_goes_to_mods() {
    let mut app = packwiz_app();
    add_from_search(&mut app);

    assert_eq!(added_paths(&app), ["/p/mods/appleskin.pw.toml"]);
}

#[test]
fn a_dependency_of_a_resource_pack_goes_to_mods() {
    let mut app = packwiz_app();
    keys(&mut app, "a");
    let mut found = addition();
    found.addons[0].folder = "resourcepacks";
    found.addons.push(NewAddon {
        slug: "library".into(),
        folder: "mods",
        ..found.addons[0].clone()
    });
    keys(&mut app, "x");
    choose_first_hit(&mut app, found);

    assert_eq!(
        added_paths(&app),
        [
            "/p/mods/library.pw.toml",
            "/p/resourcepacks/appleskin.pw.toml"
        ]
    );
}

#[test]
fn adding_on_a_group_goes_to_its_mods() {
    let mut app = manifest_app();
    press(&mut app, &[KeyCode::End, KeyCode::Up, KeyCode::Up]);
    assert!(render(&mut app, (80, 24)).contains("group server"));
    add_from_search(&mut app);

    let text = text(&app);
    assert!(
        text.contains("use modrinth spark\n\t\tuse modrinth appleskin"),
        "{text}"
    );
}

#[test]
fn a_side_goes_to_everything_marked() {
    let mut app = manifest_app();
    keys(&mut app, "j  s");
    press(&mut app, &[KeyCode::Down, KeyCode::Down, KeyCode::Enter]);

    let changed = text(&app);
    assert!(
        changed.contains("create version=\"6.0.10\" meta:side=server"),
        "{changed}"
    );
    assert!(
        changed.contains("create-aeronautics meta:side=server"),
        "{changed}"
    );

    undo(&mut app);
    assert!(app.document().changes().is_empty());
}

#[test]
fn saving_without_the_lockfile_says_so() {
    let mut app = manifest_app();
    keys(&mut app, "jdw");
    app.on_reply(Reply::SavePlanned(Ok(SavePlan {
        changes: vec![FileChange {
            path: "mcman.kdl".into(),
            before: Some("a\n".into()),
            after: Some("b\n".into()),
        }],
        lock_problem: Some("no network".into()),
    })));
    keys(&mut app, "y");
    app.on_reply(Reply::Saved(Ok(OpenPack {
        file: PackFile::Manifest("mcman.kdl".into()),
        document: app.document().duplicate(),
        locked: LockedVersions::default(),
    })));

    let screen = render(&mut app, (80, 24));
    assert!(
        screen.contains("saved, but mcman.lock not updated: no network"),
        "{screen}"
    );
}
