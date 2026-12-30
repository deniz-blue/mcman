#![cfg(unix)]

mod common;

use std::{
    io::{Cursor, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command as Process, Stdio},
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use mcman_editing::open::open_pack;
use mcman_mmc::{Launcher, LauncherPlaces, NewInstance};
use mcman_ops::{convert::pack_file::PackFile, play::PlayTarget};
use mcman_output::TaskReporter;
use mcman_resolve::{context::AppContext, project::Project};
use mcman_store::Store;
use mcman_tui::{answer, App, IconSet, ManifestCommand, Page, Reply, WorkerRequest};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEventKind};
use tempfile::TempDir;
use zip::{write::FileOptions, ZipWriter};

use crate::common::{click, keys, mouse, press, render, with_icons};

const MANIFEST: &str = r#"meta name="neko"
platform minecraft version="1.21.1"
platform neoforge loader="21.1.1"

dir mods {
	use file "jars/own.jar"
}

dir config {
	use file "settings/a.toml"
}

target client path="build/client" type=client
"#;

const WIDE: (u16, u16) = (150, 40);
const SMALL: (u16, u16) = (80, 24);
const NARROW: (u16, u16) = (50, 20);
const TALL: (u16, u16) = (80, 80);

fn jar(mod_id: &str) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let metadata = format!("[[mods]]\nmodId = \"{mod_id}\"\nversion = \"1\"\n");
    zip.start_file("META-INF/neoforge.mods.toml", FileOptions::default())
        .expect("a file in the jar");
    zip.write_all(metadata.as_bytes())
        .expect("writes the metadata");

    zip.finish().expect("a jar").into_inner()
}

fn put(path: &Path, contents: &[u8]) {
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("a directory");
    std::fs::write(path, contents).expect("writes the file");
}

fn modrinth_that_knows_nothing() -> String {
    let server = tiny_http::Server::http("127.0.0.1:0").expect("a free port");
    let url = format!("http://{}", server.server_addr());
    thread::spawn(move || {
        for request in server.incoming_requests() {
            let _ = request.respond(tiny_http::Response::from_string("{}"));
        }
    });

    url
}

struct Playground {
    project: TempDir,
    prism: TempDir,
    programs: TempDir,
    context: AppContext,
    app: App,
}

impl Playground {
    async fn new() -> Self {
        Self::with_manifest(MANIFEST).await
    }

    async fn with_manifest(manifest_text: &str) -> Self {
        let project = TempDir::new().expect("a temp dir");
        let prism = TempDir::new().expect("a temp dir");
        let programs = TempDir::new().expect("a temp dir");
        put(&project.path().join("mcman.kdl"), manifest_text.as_bytes());
        put(&project.path().join("jars/own.jar"), &jar("own"));
        put(&project.path().join("settings/a.toml"), b"a=1\n");
        let program = programs.path().join("fake-launcher");
        put(
            &program,
            b"#!/bin/bash\necho \"$*\" >> \"${0%/*}/launched\"\n\
              [ -e \"${0%/*}/stays-up\" ] || exit 0\n\
              echo $$ > \"${0%/*}/pid\"\n\
              for i in {1..300}; do sleep 0.1; done\n",
        );
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).expect("runs");

        let store = Store::open(programs.path().join("store"))
            .await
            .expect("the store opens");
        let mut context = AppContext::new(Arc::new(store));
        context.api_urls.modrinth = modrinth_that_knows_nothing();
        let places = LauncherPlaces {
            data_folder_override: Some(prism.path().to_owned()),
            prism_program: Some(program),
            ..LauncherPlaces::default()
        };
        let manifest = PackFile::Manifest(project.path().join("mcman.kdl"));
        let pack = open_pack(manifest).expect("the pack opens");
        let app = with_icons(App::new(pack), IconSet::Plain).with_launcher_places(places);

        Self {
            project,
            prism,
            programs,
            context,
            app,
        }
    }

    async fn settle_at(&mut self, mut now: Instant) {
        for _ in 0..20 {
            let commands = self.app.take_commands(now);
            if commands.is_empty() {
                return;
            }
            for command in commands {
                let reply = answer(&self.context, command).await;
                self.app.on_reply(reply);
            }
            now = Instant::now();
        }
        panic!("it never settles");
    }

    async fn settle(&mut self) {
        self.settle_at(Instant::now()).await;
    }

    async fn look_again(&mut self) {
        self.settle_at(Instant::now() + Duration::from_secs(2))
            .await;
    }

    async fn press(&mut self, codes: &[KeyCode]) {
        press(&mut self.app, codes);
        self.settle().await;
    }

    async fn play(&mut self) {
        self.press(&[KeyCode::End, KeyCode::Char('p')]).await;
    }

    async fn play_in_a_new_instance(&mut self) {
        self.play().await;
        self.press(&[KeyCode::Enter]).await;
        self.look_again().await;
    }

    fn screen(&mut self) -> String {
        render(&mut self.app, SMALL)
    }

    fn file(&self, relative: &str) -> String {
        std::fs::read_to_string(self.project.path().join(relative)).expect("reads")
    }

    fn instance_folder(&self) -> PathBuf {
        self.prism.path().join("instances/neko")
    }

    fn game_folder(&self) -> PathBuf {
        self.instance_folder().join("minecraft")
    }

    async fn made_by_hand(&self, name: &str, minecraft: &str) {
        let program = self.programs.path().join("fake-launcher");
        let launcher = Launcher::with_data_folder(program.as_os_str(), self.prism.path());
        let project = Project::load(self.project.path().join("mcman.kdl"))
            .await
            .expect("loads");
        let target =
            PlayTarget::resolve(&self.context, &project, "client", &TaskReporter::silent())
                .await
                .expect("can be played");
        let new = NewInstance {
            minecraft: minecraft.to_owned(),
            ..target.new_instance(name)
        };
        launcher.create_instance(&new).await.expect("made");
    }

    async fn launched(&self) -> usize {
        tokio::time::sleep(Duration::from_millis(300)).await;

        let log = std::fs::read_to_string(self.programs.path().join("launched"));

        log.map_or(0, |log| {
            assert!(log.lines().all(|line| line == "--launch neko"), "{log}");
            log.lines().count()
        })
    }

    fn launcher_stays_up(&self) {
        put(&self.programs.path().join("stays-up"), b"");
    }

    fn close_the_launcher(&self) {
        let pid = std::fs::read_to_string(self.programs.path().join("pid")).expect("it is up");
        let closed = Process::new("kill")
            .arg(pid.trim())
            .status()
            .expect("kill runs");
        assert!(closed.success());
        thread::sleep(Duration::from_millis(200));
    }

    fn start_a_game(&self) {
        let java = self.programs.path().join("java");
        std::os::unix::fs::symlink("/bin/bash", &java).expect("links");
        let mut game = Process::new(&java)
            .args([
                "-c",
                "echo ready; for i in {1..600}; do sleep 0.05; done",
                "--",
            ])
            .arg(format!(
                "-Djava.library.path={}",
                self.instance_folder().join("natives").display()
            ))
            .stdout(Stdio::piped())
            .spawn()
            .expect("starts");
        let mut ready = [0; 6];
        std::io::Read::read_exact(game.stdout.as_mut().expect("piped"), &mut ready)
            .expect("is ready");
        thread::spawn(move || game.wait());
    }
}

fn without_spaces(text: &str) -> String {
    text.split_whitespace().collect()
}

fn manifest_of_mistakes() -> String {
    format!("{MANIFEST}{}", "platfrom paper\n".repeat(20))
}

fn assert_every_reason_was_shown(screens: &[String], whole: &str) {
    for reason in whole.split("; ") {
        let reason = without_spaces(reason);
        assert!(
            screens.iter().any(|screen| screen.contains(&reason)),
            "`{reason}` is never whole on screen:\n{}",
            screens.join("\n")
        );
    }
}

fn assert_shows(screen: &str, wanted: &[&str]) {
    for text in wanted {
        assert!(screen.contains(text), "no `{text}` in:\n{screen}");
    }
}

fn assert_hides(screen: &str, unwanted: &[&str]) {
    for text in unwanted {
        assert!(!screen.contains(text), "`{text}` in:\n{screen}");
    }
}

#[tokio::test]
async fn a_client_target_can_be_played_and_every_target_built() {
    let mut playground = Playground::new().await;
    press(&mut playground.app, &[KeyCode::End]);

    let client = render(&mut playground.app, WIDE);
    assert_shows(&client, &["Play and edit", "Build", "play", "build"]);

    let server = MANIFEST.replace("type=client", "type=server");
    let mut app = with_icons(
        common::app_of(&server, Path::new("mcman.kdl")),
        IconSet::Plain,
    );
    press(&mut app, &[KeyCode::End]);
    let server = render(&mut app, WIDE);
    assert_shows(&server, &["Build", "build"]);
    assert_hides(&server, &["Play and edit", "play"]);
}

#[tokio::test]
async fn the_first_play_asks_for_an_instance_and_launches_nothing() {
    let mut playground = Playground::new().await;
    playground.made_by_hand("mine", "1.21.1").await;
    playground.made_by_hand("ancient", "1.12.2").await;

    playground.play().await;

    let screen = playground.screen();
    assert_shows(
        &screen,
        &[
            "play in",
            "New instance",
            "mine",
            "1.21.1  NeoForge",
            "other versions",
        ],
    );
    assert_hides(&screen, &["ancient"]);
    keys(&mut playground.app, "anc");
    assert_shows(&playground.screen(), &["ancient", "1.12.2"]);
    press(&mut playground.app, &[KeyCode::Esc]);

    playground.press(&[KeyCode::Down, KeyCode::Enter]).await;

    assert_shows(&playground.screen(), &["mine", "Launch", "Open folder"]);
    assert_eq!(playground.launched().await, 0);
    click(&mut playground.app, SMALL, "Open folder");
    let folder = playground.prism.path().join("instances/mine/minecraft");
    assert_eq!(
        playground.app.take_url_request(),
        Some(folder.display().to_string())
    );

    playground.press(&[KeyCode::Esc]).await;
    playground.play().await;
    assert_shows(&playground.screen(), &["mine", "Launch"]);
    assert_hides(&playground.screen(), &["play in"]);
}

#[tokio::test]
async fn a_long_instance_filter_keeps_its_end_on_screen() {
    let mut playground = Playground::new().await;
    playground.play().await;

    keys(&mut playground.app, &"x".repeat(100));
    keys(&mut playground.app, "zzz");

    let screen = playground.screen();
    assert!(screen.contains("xzzz"), "{screen}");
}

#[tokio::test]
async fn a_pasted_instance_filter_picks_the_instance_it_names() {
    let mut playground = Playground::new().await;
    playground.made_by_hand("mine", "1.21.1").await;
    playground.made_by_hand("spare", "1.21.1").await;
    playground.play().await;

    playground.app.on_paste("spare");
    playground.press(&[KeyCode::Enter]).await;

    assert_shows(&playground.screen(), &["spare", "Launch", "Open folder"]);
}

#[tokio::test]
async fn a_new_instance_is_made_picked_and_launched_on_the_next_press() {
    let mut playground = Playground::new().await;

    playground.play_in_a_new_instance().await;

    assert!(playground.instance_folder().join("instance.cfg").is_file());
    assert_shows(&render(&mut playground.app, WIDE), &["neko", "Launch"]);
    assert_eq!(playground.launched().await, 0);

    playground.press(&[KeyCode::Enter]).await;

    assert_eq!(playground.launched().await, 1);
    assert!(playground.game_folder().join("mods/own.jar").is_file());
}

#[tokio::test]
async fn files_of_its_own_wait_for_an_answer_that_is_not_chosen_beforehand() {
    let mut playground = Playground::new().await;
    playground.play_in_a_new_instance().await;
    let game = playground.game_folder();
    put(&game.join("mods/extra.jar"), &jar("extra"));

    playground.press(&[KeyCode::Enter]).await;

    assert_shows(
        &playground.screen(),
        &["1 mod of its own", "Keep them", "Replace them"],
    );
    playground.press(&[KeyCode::Enter]).await;
    assert_eq!(playground.launched().await, 0);
    assert!(game.join("mods/extra.jar").is_file());
    assert!(!game.join("mods/own.jar").exists());

    playground.press(&[KeyCode::Left, KeyCode::Enter]).await;

    assert_eq!(playground.launched().await, 1);
    assert!(!game.join("mods/extra.jar").exists());
    assert_shows(&playground.screen(), &["old files", "mcman-backups/"]);
}

#[tokio::test]
async fn a_clicked_answer_keeps_their_files() {
    let mut playground = Playground::new().await;
    playground.play_in_a_new_instance().await;
    let game = playground.game_folder();
    put(&game.join("mods/extra.jar"), &jar("extra"));
    playground.press(&[KeyCode::Enter]).await;

    click(&mut playground.app, SMALL, "Keep them");
    playground.settle().await;

    assert_eq!(playground.launched().await, 1);
    assert!(game.join("mods/extra.jar").is_file());
}

#[tokio::test]
async fn changes_made_in_the_game_are_listed_and_pulled_into_the_tree() {
    let mut playground = Playground::new().await;
    playground.play_in_a_new_instance().await;
    playground.press(&[KeyCode::Enter]).await;
    let game = playground.game_folder();
    put(&game.join("config/a.toml"), b"a=2\nb=3\n");
    put(&game.join("mods/extra.jar"), &jar("extra"));

    playground.look_again().await;

    assert_shows(
        &playground.screen(),
        &[
            "changed",
            "[x] + extra",
            "[x] ~ config/a.toml",
            "2 lines",
            "Pull 2",
        ],
    );
    press(&mut playground.app, &[KeyCode::Down, KeyCode::Down]);
    keys(&mut playground.app, " ");
    let screen = playground.screen();
    assert_shows(&screen, &["Pull 1", "enter pull 1", "space pick"]);
    keys(&mut playground.app, " ");

    playground.press(&[KeyCode::Enter]).await;
    playground.look_again().await;

    assert_eq!(playground.file("settings/a.toml"), "a=2\nb=3\n");
    assert!(playground.file("mcman.kdl").contains("extra.jar"));
    let screen = render(&mut playground.app, WIDE);
    assert_shows(&screen, &["pulled 2", "target client", "Open folder"]);
    assert_hides(&screen, &["[x]", "Pull 2"]);
    press(
        &mut playground.app,
        &[KeyCode::Esc, KeyCode::Up, KeyCode::Up, KeyCode::Right],
    );
    assert_shows(&render(&mut playground.app, WIDE), &["extra.jar"]);
}

#[tokio::test]
async fn a_pull_that_lands_under_the_help_page_closes_neither_it_nor_the_game() {
    let mut playground = Playground::new().await;
    playground.play_in_a_new_instance().await;
    playground.press(&[KeyCode::Enter]).await;
    put(
        &playground.game_folder().join("mods/extra.jar"),
        &jar("extra"),
    );
    playground.look_again().await;

    press(&mut playground.app, &[KeyCode::Down, KeyCode::Enter]);
    keys(&mut playground.app, "?");
    playground.look_again().await;

    assert!(playground.file("mcman.kdl").contains("extra.jar"));
    assert!(matches!(playground.app.page(), Page::Help { .. }));
    press(&mut playground.app, &[KeyCode::Esc]);
    assert!(matches!(playground.app.page(), Page::Play(_)));
}

#[tokio::test]
async fn files_a_pull_puts_in_a_copied_folder_are_counted_again() {
    let manifest = MANIFEST.replace("use file \"settings/a.toml\"", "use folder \"settings\"");
    let mut playground = Playground::with_manifest(&manifest).await;
    playground.play_in_a_new_instance().await;
    playground.press(&[KeyCode::Enter]).await;
    put(&playground.game_folder().join("config/b.toml"), b"b=1\n");
    playground.look_again().await;

    press(&mut playground.app, &[KeyCode::Down]);
    keys(&mut playground.app, " ");
    playground.press(&[KeyCode::Enter]).await;
    playground.look_again().await;
    playground.press(&[KeyCode::Esc]).await;

    assert_eq!(playground.file("settings/b.toml"), "b=1\n");
    let screen = render(&mut playground.app, WIDE);
    let folder = screen
        .lines()
        .find(|line| line.contains("settings"))
        .expect("the folder has a row");
    assert!(folder.trim_end().ends_with('2'), "{screen}");
}

#[tokio::test]
async fn unsaved_edits_go_through_the_save_step_before_playing() {
    let mut playground = Playground::new().await;
    press(&mut playground.app, &[KeyCode::Down, KeyCode::Delete]);
    press(&mut playground.app, &[KeyCode::Enter]);
    assert_eq!(playground.file("mcman.kdl"), MANIFEST);

    playground.play().await;

    assert_hides(&playground.screen(), &["New instance"]);
    playground
        .app
        .on_key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    playground.settle().await;

    assert_ne!(playground.file("mcman.kdl"), MANIFEST);
    assert_shows(&playground.screen(), &["play in", "New instance"]);
}

#[tokio::test]
async fn a_running_game_shows_its_time_and_only_capital_k_kills_it() {
    let mut playground = Playground::new().await;
    playground.play_in_a_new_instance().await;
    playground.start_a_game();
    playground.look_again().await;

    let screen = playground.screen();
    assert_shows(&screen, &["* 0:0", "Kill", "Restart", "K kill"]);
    assert_hides(&screen, &["Launch"]);
    playground
        .press(&[KeyCode::Char('k'), KeyCode::Char('j')])
        .await;
    assert_shows(&playground.screen(), &["Kill"]);

    playground.press(&[KeyCode::Char('K')]).await;
    playground.look_again().await;

    assert_shows(&playground.screen(), &["Launch"]);
    assert_hides(&playground.screen(), &["Kill"]);
    assert_eq!(playground.launched().await, 0);
}

#[tokio::test]
async fn a_launch_is_waited_for_as_long_as_the_launcher_is_up() {
    let mut playground = Playground::new().await;
    playground.play_in_a_new_instance().await;
    playground.launcher_stays_up();

    playground.press(&[KeyCode::Enter]).await;
    assert_eq!(playground.launched().await, 1);
    playground
        .settle_at(Instant::now() + Duration::from_secs(3600))
        .await;

    assert_hides(&playground.screen(), &["Launch", "Kill"]);

    playground.close_the_launcher();
    playground.look_again().await;

    assert_shows(&playground.screen(), &["Launch"]);
}

#[tokio::test]
async fn a_launch_the_launcher_goes_quiet_on_is_given_up() {
    let mut playground = Playground::new().await;
    playground.app = playground
        .app
        .with_launcher_quiet_limit(Duration::from_millis(500));
    playground.play_in_a_new_instance().await;
    playground.launcher_stays_up();

    playground.press(&[KeyCode::Enter]).await;
    assert_eq!(playground.launched().await, 1);
    playground.look_again().await;
    tokio::time::sleep(Duration::from_millis(700)).await;
    playground.look_again().await;

    assert_shows(
        &playground.screen(),
        &["the game did not start, check Prism", "Launch"],
    );

    playground.start_a_game();
    playground.look_again().await;

    assert_hides(&playground.screen(), &["did not start", "Launch"]);
    assert_shows(&playground.screen(), &["Kill"]);
    playground.close_the_launcher();
}

#[tokio::test]
async fn restart_stops_the_game_and_launches_again() {
    let mut playground = Playground::new().await;
    playground.play_in_a_new_instance().await;
    playground.start_a_game();
    playground.look_again().await;

    playground.press(&[KeyCode::Left, KeyCode::Enter]).await;

    assert_eq!(playground.launched().await, 1);
    assert!(playground.game_folder().join("mods/own.jar").is_file());
}

#[tokio::test]
async fn a_play_that_would_undo_changes_offers_pull_and_play_anyway() {
    let mut playground = Playground::new().await;
    playground.play_in_a_new_instance().await;
    playground.press(&[KeyCode::Enter]).await;
    let jar = playground.game_folder().join("mods/own.jar");
    std::fs::remove_file(&jar).expect("removed");
    playground.press(&[KeyCode::Esc]).await;
    playground.play().await;
    playground.look_again().await;

    click(&mut playground.app, SMALL, "Launch");
    playground.settle().await;

    assert_shows(
        &playground.screen(),
        &["playing would undo these", "- own", "Pull 1", "Play anyway"],
    );
    assert_eq!(playground.launched().await, 1);
    assert!(!jar.exists());

    click(&mut playground.app, SMALL, "Play anyway");
    playground.settle().await;

    assert_eq!(playground.launched().await, 2);
    assert!(jar.is_file());
}

#[tokio::test]
async fn building_a_target_leaves_the_launcher_alone() {
    let mut playground = Playground::new().await;

    playground.press(&[KeyCode::End, KeyCode::Char('b')]).await;

    assert!(playground
        .project
        .path()
        .join("build/client/mods/own.jar")
        .is_file());
    assert_shows(&playground.screen(), &["built client"]);
    assert!(!playground.prism.path().join("instances").exists());
}

#[tokio::test]
async fn a_manifest_that_cannot_be_read_says_why_and_where() {
    let playground = Playground::new().await;
    let manifest = playground.project.path().join("mcman.kdl");

    for (text, reason) in [
        (
            "platform minecraft version=\"1.21.1\"\nplatfrom paper\n",
            "line 2: ",
        ),
        ("dir mods {\n", "line 1: "),
    ] {
        put(&manifest, text.as_bytes());
        let command = WorkerRequest::Manifest(ManifestCommand::Check(manifest.clone()));
        let Reply::Checked(Err(message)) = answer(&playground.context, command).await else {
            panic!("{text} was read");
        };
        assert!(message.contains(reason), "{message}");
    }
}

impl Playground {
    fn break_the_manifest(&self) {
        put(
            &self.project.path().join("mcman.kdl"),
            manifest_of_mistakes().as_bytes(),
        );
    }

    async fn why_it_cannot_be_read(&self) -> String {
        let command = WorkerRequest::Manifest(ManifestCommand::Check(
            self.project.path().join("mcman.kdl"),
        ));
        let Reply::Checked(Err(reason)) = answer(&self.context, command).await else {
            panic!("it was read");
        };

        reason
    }

    async fn screens_on_the_way(&mut self, code: KeyCode) -> Vec<String> {
        let mut screens = vec![without_spaces(&render(&mut self.app, NARROW))];
        for _ in 0..60 {
            self.press(&[code]).await;
            screens.push(without_spaces(&render(&mut self.app, NARROW)));
        }

        screens
    }
}

#[tokio::test]
async fn a_long_reason_for_not_opening_play_is_wrapped_and_can_be_read_to_the_end() {
    let mut playground = Playground::new().await;
    playground.break_the_manifest();
    let reason = playground.why_it_cannot_be_read().await;

    playground.play().await;
    let on_the_way_down = playground.screens_on_the_way(KeyCode::Down).await;
    let on_the_way_up = playground.screens_on_the_way(KeyCode::Up).await;

    assert_every_reason_was_shown(&on_the_way_down, &reason);
    assert_eq!(on_the_way_up.last(), on_the_way_down.first());
    for _ in 0..60 {
        let wheel = MouseEventKind::ScrollDown;
        mouse(&mut playground.app, wheel, (10, 10), Instant::now());
        render(&mut playground.app, NARROW);
    }
    assert_eq!(
        Some(&without_spaces(&render(&mut playground.app, NARROW))),
        on_the_way_down.last()
    );
}

#[tokio::test]
async fn a_manifest_broken_while_playing_says_why_once_until_it_is_mended() {
    let mut playground = Playground::new().await;
    playground.play_in_a_new_instance().await;
    playground.break_the_manifest();
    let reason = playground.why_it_cannot_be_read().await;

    playground.press(&[KeyCode::Enter]).await;
    playground.look_again().await;
    let whole = without_spaces(&render(&mut playground.app, TALL));
    let shown = without_spaces(&reason.replace("; ", "\n"));
    assert_eq!(whole.matches(&shown).count(), 1, "{whole}");
    let screen = render(&mut playground.app, TALL);
    assert!(
        screen.lines().all(|row| row.matches("line ").count() <= 1),
        "{screen}"
    );

    let on_the_way_down = playground.screens_on_the_way(KeyCode::Down).await;
    assert_every_reason_was_shown(&on_the_way_down, &reason);
    let on_the_way_up = playground.screens_on_the_way(KeyCode::Up).await;
    let top = on_the_way_up.last().expect("screens");
    assert!(top.contains("prismneko"), "{top}");

    put(
        &playground.project.path().join("mcman.kdl"),
        MANIFEST.as_bytes(),
    );
    playground.look_again().await;
    assert_hides(&playground.screen(), &["could not read", "platfrom"]);
}
