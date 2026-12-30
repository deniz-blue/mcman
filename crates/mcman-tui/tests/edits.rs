mod common;

use common::*;
use mcman_edit::NewAddon;
use mcman_ops::resolve::broken::BrokenEntrySummary;
use mcman_ops::{
    convert::pack_file::PackFile,
    editing::{
        describe::{DescriptionKey, Descriptions},
        lock::LockedVersions,
        open::OpenPack,
        save::{LockProblem, SavePlan},
    },
};
use mcman_tui::{App, Command, Page, Reply, SaveCommand, Settings, SortOrder};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::path::Path;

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
    keys(&mut app, "jjjj");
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

#[test]
fn an_edit_is_marked_and_undone() {
    let mut app = manifest_app();
    keys(&mut app, "jd");
    assert!(!app.document().changes().is_empty());
    assert!(render(&mut app, (80, 24)).contains("💾"));

    undo(&mut app);
    assert!(app.document().changes().is_empty());
}

#[test]
fn moving_puts_the_entry_into_the_folder_under_the_cursor() {
    let mut app = manifest_app();
    keys(&mut app, "jm");
    assert!(render(&mut app, (80, 24)).contains("put down"));

    keys(&mut app, "jjjjj");
    press(&mut app, &[KeyCode::Enter]);
    let text = changed_text(&app);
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
    let screen = render(&mut app, (50, 20));
    for part in ["unsaved changes", " save ", " don't save ", "esc cancel"] {
        assert!(screen.contains(part), "{part}:\n{screen}");
    }

    keys(&mut app, "d");
    assert!(app.has_quit());
}

#[test]
fn a_mark_never_lands_on_another_entry() {
    let mut app = manifest_app();
    keys(&mut app, "jj kk");
    add_from_search(&mut app);
    press(&mut app, &[KeyCode::Home]);
    keys(&mut app, "jjjjd");

    let text = changed_text(&app);
    assert!(text.contains("appleskin") && text.contains("create-aeronautics"));
    assert!(!text.contains("modrinth create version"), "{text}");
}

#[test]
fn a_folded_folder_stays_folded_when_the_lines_above_go() {
    let mut app = manifest_app();
    keys(&mut app, "jjj");
    press(&mut app, &[KeyCode::Left]);
    press(&mut app, &[KeyCode::Home]);
    keys(&mut app, "jjjjd");

    let screen = render(&mut app, (80, 24));
    assert!(screen.contains("▸ 📁 ./"), "{screen}");
}

#[test]
fn nothing_interrupts_a_save() {
    let mut app = manifest_app();
    keys(&mut app, "jdw");
    app.on_reply(plan("a\n", "b\n"));
    keys(&mut app, "yq");
    app.on_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));

    assert!(!app.has_quit());
    assert!(matches!(app.page(), Page::Tree));
}

#[test]
fn the_quit_question_is_not_replaced_by_the_preview() {
    let mut app = manifest_app();
    keys(&mut app, "jdwq");
    app.on_reply(plan("a\n", "b\n"));

    assert!(app.is_asking_to_quit());
}

#[test]
fn a_metafile_without_a_side_starts_on_both() {
    let mut app = packwiz_app();
    keys(&mut app, "jjs");
    press(&mut app, &[KeyCode::Enter]);

    let metafile = changed_text(&app);
    assert!(metafile.contains("side = \"both\""), "{metafile}");
}

#[test]
fn choosing_what_is_already_set_is_not_an_edit() {
    let mut app = manifest_app();
    keys(&mut app, "js");
    press(&mut app, &[KeyCode::Enter]);

    let screen = render(&mut app, (80, 24));
    assert!(!screen.contains("ctrl+s"), "{screen}");
}

#[test]
fn escape_without_a_filter_keeps_the_cursor() {
    let mut app = manifest_app();
    keys(&mut app, "jj");
    press(&mut app, &[KeyCode::Esc]);
    keys(&mut app, "d");

    let text = changed_text(&app);
    assert!(text.contains("modrinth create version"), "{text}");
    assert!(!text.contains("create-aeronautics"), "{text}");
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
    search(&mut app, "x");
    let mut found = addition();
    found.addons[0].folder = "resourcepacks";
    found.addons.push(NewAddon {
        folder: "mods",
        ..modrinth_addon("library", "mods")
    });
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
    add_from_search(&mut app);

    let text = changed_text(&app);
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

    let changed = changed_text(&app);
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
        changes: vec![mcman_edit::FileChange {
            path: "mcman.kdl".into(),
            before: Some("a\n".into()),
            after: Some("b\n".into()),
        }],
        lock_problem: Some(LockProblem::LockfileNotUpdated("no network".into())),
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

#[test]
fn every_entry_that_was_not_locked_is_named_with_its_reason() {
    let names = ["sodium", "lithium", "iris", "chunky", "spark", "create"];
    let unlocked = names.map(|name| BrokenEntrySummary {
        name: name.to_owned(),
        reason: format!("404 Not Found for {name}"),
        help: Some("Try again later.".to_owned()),
    });
    let mut app = manifest_app();
    keys(&mut app, "jdw");
    app.on_reply(Reply::SavePlanned(Ok(SavePlan {
        changes: vec![mcman_edit::FileChange {
            path: "mcman.kdl".into(),
            before: Some("a\n".into()),
            after: Some("b\n".into()),
        }],
        lock_problem: Some(LockProblem::EntriesNotLocked(unlocked.to_vec())),
    })));

    let changes = render(&mut app, (80, 24));
    keys(&mut app, "y");
    app.on_reply(Reply::Saved(Ok(OpenPack {
        file: PackFile::Manifest("mcman.kdl".into()),
        document: app.document().duplicate(),
        locked: LockedVersions::default(),
    })));
    let saved = render(&mut app, (80, 24));

    for screen in [changes, saved] {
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
        matches!(command, Command::Save(SaveCommand::WriteAs { output, .. }) if output == Path::new("/nowhere/copy.zip"))
    });
    assert!(asked_to_write);
}

const INCLUDE_BLOCK: &str = "platform minecraft version=\"1.21.1\"\nuse modrinth lithium\n\
    include mrpack {\n    use modrinth season\n    exclude modrinth sodium\n}\n";

#[test]
fn what_is_put_down_on_an_include_block_goes_after_it() {
    let mut app = app_of(INCLUDE_BLOCK, Path::new("mcman.kdl"));

    keys(&mut app, "m");
    press(&mut app, &[KeyCode::End, KeyCode::Enter]);

    let text = changed_text(&app);
    assert!(text.ends_with("}\nuse modrinth lithium\n"), "{text}");
}

#[test]
fn adding_on_an_include_block_offers_what_goes_beside_it() {
    let mut app = app_of(INCLUDE_BLOCK, Path::new("mcman.kdl"));

    press(&mut app, &[KeyCode::End]);
    keys(&mut app, "a");

    let screen = render(&mut app, (100, 30));
    assert!(screen.contains("another modpack"), "{screen}");
}

#[test]
fn rows_that_change_order_leave_the_same_entry_selected() {
    let manifest = "dir mods {\n\tuse modrinth ae2\n\tuse modrinth appleskin\n}\n";
    let mut app = app_of(manifest, Path::new("mcman.kdl")).with_settings(
        Settings {
            sort: SortOrder::Name,
            ..Settings::default()
        },
        None,
    );
    let ae2 = app.document().entries()[0].children[0]
        .addon
        .clone()
        .unwrap();
    let title = titled("Applied Energistics 2");
    keys(&mut app, "j");

    app.on_reply(Reply::Described(Descriptions::from([(
        DescriptionKey::of(&ae2),
        Some(title),
    )])));
    keys(&mut app, "d");

    assert!(changed_text(&app).contains("appleskin"));
    assert!(!changed_text(&app).contains("ae2"));
}
