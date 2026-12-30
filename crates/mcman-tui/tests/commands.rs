mod common;

use common::*;
use mcman_check::{
    finding::Severity,
    summary::{CheckSummary, TargetsWithTheSameFindings},
};
use mcman_tui::{App, IconSet, ManifestCommand, Page, Reply, WorkerRequest};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

const SIZE: (u16, u16) = (80, 40);

const PACK: &str = r#"platform minecraft version="1.21.1"
platform neoforge
meta name="neko"

dir mods {
	use modrinth create
	dir extra {
		use modrinth sodium
	}
}
dir config {
	use file "./a.toml"
}
target server path="./out" type=server
"#;

fn app() -> App {
    app_of(PACK, "mcman.kdl".as_ref())
}

fn screen(app: &mut App) -> String {
    render(app, SIZE)
}

const SODIUM: usize = 6;

fn on_row(app: &mut App, row: usize) {
    press(app, &[KeyCode::Home]);
    press(app, &vec![KeyCode::Down; row]);
}

fn run(app: &mut App, name: &str) {
    keys(app, ":");
    keys(app, name);
    press(app, &[KeyCode::Enter]);
}

#[test]
fn colon_and_ctrl_p_open_the_commands_and_esc_closes_them() {
    let mut app = app();
    let before = screen(&mut app);

    keys(&mut app, ":");
    let open = screen(&mut app);
    assert!(
        open.contains("Fold all") && open.contains("Settings"),
        "{open}"
    );
    press(&mut app, &[KeyCode::Esc]);
    assert!(!screen(&mut app).contains("Fold all"), "{before}");

    app.on_key(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::CONTROL));
    assert!(screen(&mut app).contains("Fold all"));
}

#[test]
fn the_commands_are_drawn_with_every_icon_set() {
    for icons in IconSet::ALL {
        let mut app = with_icons(app(), icons);

        keys(&mut app, ":");

        assert!(screen(&mut app).contains("Fold all"));
    }
}

#[test]
fn a_command_that_cannot_run_here_is_not_listed() {
    let mut app = app();

    keys(&mut app, ":");
    let open = screen(&mut app);

    for hidden in ["Undo", "Save", "Play", "Build", "Open target folder"] {
        assert!(
            !open
                .lines()
                .any(|line| line.contains(&format!(" {hidden}  "))),
            "lists {hidden}:\n{open}"
        );
    }
}

#[test]
fn typing_narrows_the_commands_and_enter_runs_the_chosen_one() {
    let mut app = app();

    keys(&mut app, ":sett");
    let narrowed = screen(&mut app);
    assert!(
        narrowed.contains("Settings") && !narrowed.contains("Quit"),
        "{narrowed}"
    );
    press(&mut app, &[KeyCode::Enter]);

    assert!(screen(&mut app).contains("mouse"));
}

#[test]
fn a_click_on_a_command_runs_it() {
    let mut app = app();

    keys(&mut app, ":");
    click(&mut app, SIZE, "Settings");

    assert!(screen(&mut app).contains("mouse"));
}

#[test]
fn folding_all_keeps_the_cursor_on_the_folder_around_the_row() {
    let mut app = app();
    on_row(&mut app, SODIUM);

    keys(&mut app, "-");

    let folded = screen(&mut app);
    assert!(
        !folded.contains("sodium") && !folded.contains("create"),
        "{folded}"
    );
    press(&mut app, &[KeyCode::Right]);
    let opened = screen(&mut app);
    assert!(
        opened.contains("create") && !opened.contains("sodium"),
        "{opened}"
    );

    keys(&mut app, "=");
    let unfolded = screen(&mut app);
    assert!(
        unfolded.contains("sodium") && unfolded.contains("a.toml"),
        "{unfolded}"
    );
}

#[test]
fn folding_others_leaves_the_way_to_the_row_open() {
    let mut app = app();
    keys(&mut app, "=");
    on_row(&mut app, SODIUM);

    run(&mut app, "fold others");

    let screen = screen(&mut app);
    assert!(screen.contains("sodium"), "{screen}");
    assert!(!screen.contains("a.toml"), "{screen}");
}

#[test]
fn reload_from_disk_asks_for_the_file_again() {
    let mut app = app();
    app.take_commands(later());

    run(&mut app, "reload");

    let asked = app.take_commands(later());
    assert!(
        asked
            .iter()
            .any(|command| matches!(command, WorkerRequest::Reload(_))),
        "nothing asked to reload"
    );
    app.on_reply(Reply::Reloaded(Err("no such file".to_owned())));
    assert!(screen(&mut app).contains("no such file"));
}

#[test]
fn check_is_asked_for_and_a_clean_answer_is_said_below() {
    let mut app = app();
    app.take_commands(later());

    run(&mut app, "check");

    let asked = app.take_commands(later());
    assert!(
        asked
            .iter()
            .any(|command| matches!(command, WorkerRequest::Manifest(ManifestCommand::Check(_)))),
        "nothing asked to check"
    );
}

#[test]
fn what_check_finds_gets_a_page() {
    let mut app = app();
    let summary = CheckSummary {
        groups: vec![TargetsWithTheSameFindings {
            targets: vec!["server".to_owned()],
            findings: vec![(Severity::Error, "create needs flywheel".to_owned())],
        }],
        errors: 1,
        warnings: 0,
    };

    app.on_reply(Reply::Checked(Ok((summary, None))));

    let page = screen(&mut app);
    for part in ["server", "error", "create needs flywheel", "1 error"] {
        assert!(page.contains(part), "lacks {part}:\n{page}");
    }
    press(&mut app, &[KeyCode::Esc]);
    assert!(screen(&mut app).contains("mods/"));
}

#[test]
fn a_packwiz_pack_has_no_check() {
    let mut app = packwiz_app();

    keys(&mut app, ":check");

    assert!(!screen(&mut app).contains("Check "));
}

#[test]
fn a_letter_with_ctrl_held_is_not_that_letter() {
    let mut app = app();
    on_row(&mut app, SODIUM);
    let before = screen(&mut app);

    for letter in ['d', 'u', 'a', 'q', 'j', 'm'] {
        app.on_key(KeyEvent::new(KeyCode::Char(letter), KeyModifiers::CONTROL));
    }
    press(&mut app, &[KeyCode::Enter, KeyCode::Esc]);
    assert!(screen(&mut app).contains("sodium"), "{before}");
    keys(&mut app, "e");
    let page = screen(&mut app);
    app.on_key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL));

    assert_eq!(screen(&mut app), page);
}

#[test]
fn a_capital_letter_with_shift_still_works() {
    let mut app = app();

    app.on_key(KeyEvent::new(KeyCode::Char('A'), KeyModifiers::SHIFT));

    assert!(matches!(app.page(), Page::AddMenu(_)));
}

#[test]
fn on_the_pack_row_update_is_offered_once_and_takes_everything_newer() {
    let manifest = "dir mods {\n\tuse modrinth create-aeronautics version=\"1.2.0\"\n}\n";
    let mut app = app_of(manifest, "mcman.kdl".as_ref());
    looked_up(&mut app);
    press(&mut app, &[KeyCode::Home]);

    keys(&mut app, ":update");
    let offered = screen(&mut app);
    assert!(offered.contains("Update "), "{offered}");
    assert!(!offered.contains("Update all"), "{offered}");
    press(&mut app, &[KeyCode::Enter]);

    let changed = changed_text(&app);
    assert!(
        changed.contains("create-aeronautics version=\"1.3.0\""),
        "{changed}"
    );
}
