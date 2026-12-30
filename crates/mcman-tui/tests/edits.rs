mod common;

use common::*;
use mcman_edit::NewAddon;
use mcman_editing::{
    describe::{DescriptionKey, Descriptions},
    lock::LockedVersions,
    open::OpenPack,
    save::{LockProblem, SavePlan},
};
use mcman_ops::convert::pack_file::PackFile;
use mcman_resolve::broken::BrokenEntrySummary;
use mcman_tui::{App, Page, Reply, SaveCommand, Settings, SortOrder, WorkerRequest};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::path::Path;

fn changed_then_undone(app: &mut App, edit: impl FnOnce(&mut App)) {
    let before = app.document().entries();
    edit(app);
    let document = app.document();
    let resolves_again = document
        .manifest()
        .is_some_and(|manifest| !manifest.entries_to_resolve_again().is_empty());
    assert!(!document.changes().is_empty() || resolves_again);

    assert!(render(app, (80, 24)).contains("💾"));

    undo(app);
    assert!(app.document().changes().is_empty());
    assert!(app
        .document()
        .manifest()
        .is_none_or(|manifest| manifest.entries_to_resolve_again().is_empty()));
    assert_eq!(app.document().entries(), before);
}

const INCLUDE_BLOCK: &str = "platform minecraft version=\"1.21.1\"\nuse modrinth lithium\n\
    include mrpack {\n    use modrinth season\n    exclude modrinth sodium\n}\n";

#[test]
fn every_edit_can_be_undone() {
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
    keys(&mut app, "jjjj");
    changed_then_undone(&mut app, |app| {
        keys(app, "sj");
        press(app, &[KeyCode::Enter]);
    });
    keys(&mut app, "j");
    changed_then_undone(&mut app, |app| keys(app, "u"));

    changed_then_undone(&mut packwiz_app(), add_from_search);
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

#[test]
fn what_is_moved_added_and_marked_is_written_where_it_was_shown() {
    let mut app = manifest_app();
    keys(&mut app, "jm");
    assert!(render(&mut app, (80, 24)).contains("put down"));
    keys(&mut app, "jjjjj");
    press(&mut app, &[KeyCode::Enter]);
    let moved = changed_text(&app);
    let after_the_config = "./luckperms.conf\"\n\tuse modrinth create version=\"6.0.10\"\n";
    assert!(moved.contains(after_the_config), "{moved}");

    let mut app = manifest_app();
    press(&mut app, &[KeyCode::End, KeyCode::Up, KeyCode::Up]);
    add_from_search(&mut app);
    let added = changed_text(&app);
    assert!(
        added.contains("use modrinth spark\n\t\tuse modrinth appleskin"),
        "{added}"
    );

    let mut app = manifest_app();
    keys(&mut app, "j  s");
    press(&mut app, &[KeyCode::Down, KeyCode::Down, KeyCode::Enter]);
    let sided = changed_text(&app);
    for line in ["create version=\"6.0.10\"", "create-aeronautics"] {
        assert!(
            sided.contains(&format!("{line} meta:side=server")),
            "{sided}"
        );
    }
    undo(&mut app);
    assert!(app.document().changes().is_empty());

    let mut app = app_of(INCLUDE_BLOCK, Path::new("mcman.kdl"));
    keys(&mut app, "m");
    press(&mut app, &[KeyCode::End, KeyCode::Enter]);
    let put_down = changed_text(&app);
    assert!(
        put_down.ends_with("}\nuse modrinth lithium\n"),
        "{put_down}"
    );

    let mut app = app_of(INCLUDE_BLOCK, Path::new("mcman.kdl"));
    press(&mut app, &[KeyCode::End]);
    keys(&mut app, "a");
    let offered = render(&mut app, (100, 30));
    assert!(offered.contains("another modpack"), "{offered}");
}

#[test]
fn the_cursor_marks_and_folds_stay_on_their_entries() {
    let mut app = manifest_app();
    keys(&mut app, "js");
    press(&mut app, &[KeyCode::Enter]);
    assert!(!render(&mut app, (80, 24)).contains("ctrl+s"));
    keys(&mut app, "j");
    press(&mut app, &[KeyCode::Esc]);
    keys(&mut app, "d");
    let text = changed_text(&app);
    assert!(text.contains("modrinth create version"), "{text}");
    assert!(!text.contains("create-aeronautics"), "{text}");

    let mut app = manifest_app();
    keys(&mut app, "jj kk");
    add_from_search(&mut app);
    press(&mut app, &[KeyCode::Home]);
    keys(&mut app, "jjjjd");
    let text = changed_text(&app);
    assert!(text.contains("appleskin") && text.contains("create-aeronautics"));
    assert!(!text.contains("modrinth create version"), "{text}");

    let mut app = manifest_app();
    keys(&mut app, "jjj");
    press(&mut app, &[KeyCode::Left]);
    press(&mut app, &[KeyCode::Home]);
    keys(&mut app, "jjjjd");
    let screen = render(&mut app, (80, 24));
    assert!(screen.contains("▸ 📁 ./"), "{screen}");

    let manifest = "dir mods {\n\tuse modrinth ae2\n\tuse modrinth appleskin\n}\n";
    let mut app = app_of(manifest, Path::new("mcman.kdl")).with_settings(
        Settings {
            sort: SortOrder::Name,
            ..Settings::default()
        },
        None,
    );
    let ae2 = app.document().entries()[0].children[0].addon().cloned();
    keys(&mut app, "j");
    app.on_reply(Reply::Described(Descriptions::from([(
        DescriptionKey::of(&ae2.expect("ae2 is an addon")),
        Some(titled("Applied Energistics 2")),
    )])));
    keys(&mut app, "d");
    let text = changed_text(&app);
    assert!(
        text.contains("appleskin") && !text.contains("ae2"),
        "{text}"
    );
}

#[test]
fn a_packwiz_pack_puts_what_is_added_in_the_folder_of_its_kind() {
    let added_paths = |app: &App| -> Vec<String> {
        app.document()
            .changes()
            .into_iter()
            .filter(|change| change.before.is_none())
            .map(|change| change.path.display().to_string())
            .collect()
    };

    let mut app = packwiz_app();
    add_from_search(&mut app);
    assert_eq!(added_paths(&app), ["/p/mods/appleskin.pw.toml"]);

    let mut app = packwiz_app();
    search(&mut app, "x");
    let primary = NewAddon {
        folder: "resourcepacks",
        ..modrinth_addon("appleskin", "mods")
    };
    let found = vec![Ok(primary), Ok(modrinth_addon("library", "mods"))];
    choose_first_hit(&mut app, found);
    assert_eq!(
        added_paths(&app),
        [
            "/p/mods/library.pw.toml",
            "/p/resourcepacks/appleskin.pw.toml"
        ]
    );

    let mut app = packwiz_app();
    keys(&mut app, "jjs");
    press(&mut app, &[KeyCode::Enter]);
    let metafile = changed_text(&app);
    assert!(metafile.contains("side = \"both\""), "{metafile}");
}

#[test]
fn unsaved_changes_are_not_lost_on_the_way_out() {
    let mut app = manifest_app();
    keys(&mut app, "jdq");
    assert!(!app.has_quit());
    let screen = render(&mut app, (50, 20));
    for part in ["unsaved changes", " save ", " don't save ", "esc cancel"] {
        assert!(screen.contains(part), "{part}:\n{screen}");
    }
    keys(&mut app, "d");
    assert!(app.has_quit());

    let mut app = manifest_app();
    keys(&mut app, "jdwq");
    app.on_reply(plan("a\n", "b\n"));
    assert!(app.is_asking_to_quit());

    let mut app = manifest_app();
    keys(&mut app, "jdw");
    app.on_reply(plan("a\n", "b\n"));
    keys(&mut app, "yq");
    app.on_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert!(!app.has_quit());
    assert!(matches!(app.page(), Page::Tree));
}

fn saved_with(problem: LockProblem) -> [String; 2] {
    let mut app = manifest_app();
    keys(&mut app, "jdw");
    app.on_reply(Reply::SavePlanned(Ok(SavePlan {
        changes: vec![mcman_edit::FileRewrite {
            path: "mcman.kdl".into(),
            before: Some("a\n".into()),
            after: Some("b\n".into()),
        }],
        lock_problem: Some(problem),
    })));
    let changes = render(&mut app, (80, 24));
    keys(&mut app, "y");
    app.on_reply(Reply::Saved(Ok(OpenPack {
        file: PackFile::Manifest("mcman.kdl".into()),
        document: app.document().duplicate(),
        locked: LockedVersions::default(),
    })));

    [changes, render(&mut app, (80, 24))]
}

#[test]
fn saving_says_what_could_not_be_locked() {
    let [_, saved] = saved_with(LockProblem::LockfileNotUpdated("no network".into()));
    assert!(
        saved.contains("saved, but mcman.lock not updated: no network"),
        "{saved}"
    );

    let names = ["sodium", "lithium", "iris", "chunky", "spark", "create"];
    let unlocked = names.map(|name| BrokenEntrySummary {
        name: name.to_owned(),
        reason: format!("404 Not Found for {name}"),
        help: Some("Try again later.".to_owned()),
    });
    for screen in saved_with(LockProblem::EntriesNotLocked(unlocked.to_vec())) {
        for name in names {
            let line = format!("{name}: 404 Not Found for {name}");
            assert!(screen.contains(&line), "{line} in\n{screen}");
        }
        assert_eq!(screen.matches("Try again later.").count(), 1, "{screen}");
    }
}

#[test]
fn save_as_asks_for_a_path_and_lists_what_is_left_behind() {
    let mut app = packwiz_app();
    keys(&mut app, "S");
    let asked = render(&mut app, (100, 30));
    assert!(asked.contains("/p/pack.toml"), "{asked}");
    assert!(asked.contains("x.mrpack"), "{asked}");

    press(&mut app, &[KeyCode::Backspace; 30]);
    keys(&mut app, "/nowhere/copy.zip");
    press(&mut app, &[KeyCode::Enter]);
    let listed = render(&mut app, (100, 30));
    assert!(listed.contains("Not carried over"), "{listed}");
    assert!(listed.contains("save anyway"), "{listed}");

    press(&mut app, &[KeyCode::Enter]);
    let asked_to_write = app.take_commands(later()).into_iter().any(|command| {
        matches!(command, WorkerRequest::Save(SaveCommand::WriteAs { output, .. }) if output == Path::new("/nowhere/copy.zip"))
    });
    assert!(asked_to_write);
}
