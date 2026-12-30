#![cfg(unix)]

mod common;

use common::building::build_all_with;
use std::{
    io::{Cursor, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::OnceLock,
    time::Duration,
};

use mcman_mmc::{Instance, Launcher};
use mcman_ops::{
    play::{
        self, list_instances, own_files::OwnFilesAnswer, pick_instance, ListedInstance,
        PlayAnswers, PlayOutcome, PlayRequest, PlayTarget,
    },
    pull::{
        apply::apply_changes, cache::ChangeCache, change::Change, find_changes, BuiltFolder,
        FolderChanges,
    },
};
use mcman_output::TaskReporter;
use mcman_resolve::{context::AppContext, project::Project, reuse::LockfileReuse};
use mcman_test_support::{fake_server::FakeServer, scratch_project::ScratchProject};
use tempfile::TempDir;
use zip::{write::FileOptions, ZipWriter};

const MANIFEST: &str = r#"
meta name="neko"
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

fn jar(mod_id: &str, version: &str) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let metadata = format!("[[mods]]\nmodId = \"{mod_id}\"\nversion = \"{version}\"\n");
    zip.start_file(
        "META-INF/neoforge.mods.toml",
        FileOptions::default().last_modified_time(zip::DateTime::default()),
    )
    .expect("a file in the jar");
    zip.write_all(metadata.as_bytes())
        .expect("writes the metadata");

    zip.finish().expect("a jar").into_inner()
}

fn put(path: &Path, contents: &[u8]) {
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("a directory");
    std::fs::write(path, contents).expect("writes the file");
}

fn fake_launcher_program() -> &'static Path {
    static PROGRAM: OnceLock<(TempDir, PathBuf)> = OnceLock::new();

    let (_, program) = PROGRAM.get_or_init(|| {
        let folder = TempDir::new().expect("a temp dir");
        let program = folder.path().join("fake-launcher");
        put(&program, b"#!/bin/sh\necho \"$4\" >> \"$2/launched\"\n");
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).expect("runs");

        (folder, program)
    });

    program
}

struct Playground {
    project: ScratchProject,
    launcher_data: TempDir,
    modrinth: FakeServer,
}

impl Playground {
    fn new() -> Self {
        let project = ScratchProject::new(MANIFEST);
        put(&project.path("jars/own.jar"), &jar("own", "2"));
        project.write("settings/a.toml", "a=1\n");
        fake_launcher_program();

        Self {
            project,
            launcher_data: TempDir::new().expect("a temp dir"),
            modrinth: FakeServer::start([("/v2/version_files", "{}")]),
        }
    }

    async fn context(&self) -> AppContext {
        let mut context = self.project.context().await;
        context.api_urls.modrinth = self.modrinth.url.clone();

        context
    }

    async fn loaded(&self) -> Project {
        Project::load(self.project.path("mcman.kdl"))
            .await
            .expect("the manifest loads")
    }

    async fn build_the_target(&self) {
        build_all_with(&self.project, &self.context().await, LockfileReuse::Prefer)
            .await
            .expect("a plain build");
    }

    fn launcher(&self) -> Launcher {
        Launcher::with_data_folder(
            fake_launcher_program().as_os_str(),
            self.launcher_data.path(),
        )
    }

    async fn target(&self) -> PlayTarget {
        PlayTarget::resolve(
            &self.context().await,
            &self.loaded().await,
            "client",
            &TaskReporter::open(),
        )
        .await
        .expect("the target can be played")
    }

    async fn instance(&self, name: &str) -> Instance {
        let target = self.target().await;

        self.launcher()
            .create_instance(&target.new_instance(name))
            .await
            .expect("the instance is made")
    }

    async fn listed(&self, instance: &Instance) -> ListedInstance {
        list_instances(
            &self.loaded().await,
            &self.target().await,
            &[self.launcher()],
        )
        .await
        .expect("instances are listed")
        .into_iter()
        .find(|listed| listed.instance.folder == instance.folder)
        .expect("the instance is listed")
    }

    async fn play(&self, instance: &Instance, answers: PlayAnswers) -> PlayOutcome {
        let request = PlayRequest {
            target: "client",
            listed: &self.listed(instance).await,
            answers,
        };
        play::launch(
            &self.context().await,
            &self.loaded().await,
            &request,
            &ChangeCache::default(),
            &TaskReporter::open(),
        )
        .await
        .expect("plays")
    }

    async fn changes(&self, instance: &Instance, cache: &ChangeCache) -> FolderChanges {
        let project = self.loaded().await;
        let built = BuiltFolder::of_instance(&project, "client", instance)
            .await
            .expect("the record is read")
            .expect("it was built into the instance");

        find_changes(
            &self.context().await,
            &project,
            &built,
            cache,
            &TaskReporter::open(),
        )
        .await
        .expect("the changes are listed")
    }

    async fn launched(&self, times: usize) -> Vec<String> {
        let log = self.launcher_data.path().join("launched");
        for _ in 0..200 {
            let lines: Vec<String> = std::fs::read_to_string(&log)
                .unwrap_or_default()
                .lines()
                .map(str::to_owned)
                .collect();
            if lines.len() >= times {
                return lines;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("the launcher was not started {times} times");
    }
}

fn is_launched(outcome: &PlayOutcome) -> bool {
    matches!(outcome, PlayOutcome::Launched { backup: None, .. })
}

fn lines(changes: &[Change]) -> Vec<String> {
    changes
        .iter()
        .map(|change| format!("{} {change}", change.event))
        .collect()
}

fn with_own_files(instance: &Instance) {
    let game = instance.game_folder();
    put(&game.join("mods/extra.jar"), &jar("extra", "1"));
    put(&game.join("mods/own-old.jar"), &jar("own", "1"));
    put(&game.join("config/theirs.toml"), b"theirs");
    put(&game.join("config/a.toml"), b"a=theirs\n");
    put(&game.join("saves/world/level.dat"), b"world");
    put(&game.join("resourcepacks/theirs.zip"), b"pack");
    put(&game.join("options.txt"), b"fov:90");
}

fn assert_untouched(game: &Path) {
    for file in [
        "saves/world/level.dat",
        "resourcepacks/theirs.zip",
        "options.txt",
    ] {
        assert!(game.join(file).is_file(), "{file}");
    }
}

#[tokio::test]
async fn playing_builds_into_the_instance_and_leaves_the_target_alone() {
    let playground = Playground::new();
    let target = playground.target().await;
    assert_eq!(target.project_name, "neko");
    let other = playground
        .launcher()
        .create_instance(&mcman_mmc::NewInstance {
            minecraft: "1.20.1".to_owned(),
            ..target.new_instance("aardvark")
        })
        .await
        .expect("made");
    let instance = playground.instance(&target.project_name).await;

    let listed = list_instances(
        &playground.loaded().await,
        &target,
        &[playground.launcher()],
    )
    .await
    .expect("listed");
    let shown: Vec<(&str, bool, bool)> = listed
        .iter()
        .map(|listed| {
            (
                listed.instance.name.as_str(),
                listed.fits_target,
                listed.is_picked,
            )
        })
        .collect();
    assert_eq!(shown, [("neko", true, false), ("aardvark", false, false)]);
    pick_instance(&playground.loaded().await, "client", &instance)
        .await
        .expect("picked");
    assert!(playground.listed(&instance).await.is_picked);
    assert!(!playground.listed(&other).await.is_picked);

    let outcome = playground.play(&instance, PlayAnswers::default()).await;

    assert!(is_launched(&outcome));
    assert_eq!(playground.launched(1).await, ["neko"]);
    assert_eq!(
        std::fs::read_to_string(instance.game_folder().join("config/a.toml")).expect("built"),
        "a=1\n"
    );
    assert!(instance.game_folder().join("mods/own.jar").is_file());
    assert!(!playground.project.path("build/client").exists());
    assert!(!playground.project.read("mcman.kdl").contains("instances"));
    assert!(!playground.project.read("mcman.lock").contains("instances"));

    playground.build_the_target().await;
    assert!(playground
        .project
        .path("build/client/mods/own.jar")
        .is_file());
    assert!(is_launched(
        &playground.play(&instance, PlayAnswers::default()).await
    ));
    assert!(playground.listed(&instance).await.is_picked);
}

#[tokio::test]
async fn files_the_instance_already_has_are_asked_about_and_can_be_kept() {
    let playground = Playground::new();
    let instance = playground.instance("theirs").await;
    with_own_files(&instance);
    let game = instance.game_folder();

    let PlayOutcome::AskAboutOwnFiles(own) =
        playground.play(&instance, PlayAnswers::default()).await
    else {
        panic!("it has to ask");
    };
    let paths = |files: &[mcman_io::relative_path::RelativePath]| {
        files.iter().map(ToString::to_string).collect::<Vec<_>>()
    };
    assert_eq!(paths(&own.mods), ["mods/extra.jar", "mods/own-old.jar"]);
    assert_eq!(paths(&own.other), ["config/a.toml", "config/theirs.toml"]);
    assert!(!game.join("mods/own.jar").exists());

    let kept = PlayAnswers {
        own_files: Some(OwnFilesAnswer::Keep),
        ..PlayAnswers::default()
    };
    assert!(is_launched(&playground.play(&instance, kept).await));

    assert!(game.join("mods/extra.jar").is_file());
    assert!(game.join("mods/own-old.jar").is_file());
    assert!(!game.join("mods/own.jar").exists());
    assert_eq!(
        std::fs::read_to_string(game.join("config/a.toml")).expect("theirs"),
        "a=theirs\n"
    );
    assert_untouched(&game);
    let found = playground.changes(&instance, &ChangeCache::default()).await;
    let listed = lines(&found.changes);
    for wanted in [
        "new mods/extra.jar",
        "new version mods/own-old.jar",
        "changed config/a.toml",
    ] {
        assert!(
            listed.iter().any(|line| line.starts_with(wanted)),
            "{wanted} in {listed:?}"
        );
    }
    assert!(is_launched(
        &playground.play(&instance, PlayAnswers::default()).await
    ));
    assert!(!game.join("mods/own.jar").exists());
}

#[tokio::test]
async fn their_own_copy_of_a_mod_is_a_conflict_only_once_the_pack_changes_it() {
    let playground = Playground::new();
    let instance = playground.instance("theirs").await;
    put(
        &instance.game_folder().join("mods/own-old.jar"),
        &jar("own", "1"),
    );
    let kept = PlayAnswers {
        own_files: Some(OwnFilesAnswer::Keep),
        ..PlayAnswers::default()
    };
    assert!(is_launched(&playground.play(&instance, kept).await));
    let theirs = |found: &FolderChanges| found.changes[0].clone();

    let found = playground.changes(&instance, &ChangeCache::default()).await;
    assert_eq!(
        lines(&found.changes),
        ["new version mods/own-old.jar: replace own.jar with `use file \"./jars/own-old.jar\"`"]
    );
    assert!(!theirs(&found).is_picked_by_default);

    put(&playground.project.path("jars/own.jar"), &jar("own", "3"));
    let found = playground.changes(&instance, &ChangeCache::default()).await;
    assert!(theirs(&found).is_conflict, "{}", theirs(&found));

    put(&playground.project.path("jars/own.jar"), &jar("own", "2"));
    let found = playground.changes(&instance, &ChangeCache::default()).await;
    apply_changes(
        &playground.context().await,
        &playground.loaded().await,
        &found,
        &[theirs(&found)],
    )
    .await
    .expect("pulls");
    assert!(playground
        .project
        .read("mcman.kdl")
        .contains("jars/own-old.jar"));
    assert!(is_launched(
        &playground.play(&instance, PlayAnswers::default()).await
    ));
    let game = instance.game_folder();
    assert!(game.join("mods/own-old.jar").is_file());
    assert!(!game.join("mods/own.jar").exists());
}

#[tokio::test]
async fn what_was_in_the_instance_before_is_picked_only_once_it_changes() {
    let playground = Playground::new();
    let instance = playground.instance("theirs").await;
    with_own_files(&instance);
    let game = instance.game_folder();
    let picked = |found: &FolderChanges| -> Vec<String> {
        found
            .changes
            .iter()
            .filter(|change| change.is_picked_by_default)
            .map(|change| change.path.clone())
            .collect()
    };
    let kept = PlayAnswers {
        own_files: Some(OwnFilesAnswer::Keep),
        ..PlayAnswers::default()
    };
    assert!(is_launched(&playground.play(&instance, kept).await));

    let found = playground.changes(&instance, &ChangeCache::default()).await;
    assert_eq!(picked(&found), Vec::<String>::new());

    put(&game.join("mods/added.jar"), &jar("added", "1"));
    put(&game.join("config/a.toml"), b"a=edited in game\n");
    let cache = ChangeCache::default();
    let found = playground.changes(&instance, &cache).await;
    assert_eq!(picked(&found), ["mods/added.jar", "config/a.toml"]);

    let taken: Vec<Change> = found
        .changes
        .iter()
        .filter(|change| change.is_picked_by_default)
        .cloned()
        .collect();
    apply_changes(
        &playground.context().await,
        &playground.loaded().await,
        &found,
        &taken,
    )
    .await
    .expect("pulls");
    let found = playground.changes(&instance, &cache).await;
    assert_eq!(picked(&found), Vec::<String>::new());
}

fn index_entry(game: &Path, slug: &str, filename: &str) -> PathBuf {
    let path = game.join(format!("mods/.index/{slug}.pw.toml"));
    let metafile = format!(
        "name = '{slug}'\nfilename = '{filename}'\nside = 'both'\n\
         x-prismlauncher-loaders = ['neoforge']\n\
         [download]\nmode = 'url'\nurl = ''\nhash-format = 'sha512'\nhash = ''\n"
    );
    put(&path, metafile.as_bytes());

    path
}

#[tokio::test]
async fn replacing_takes_the_index_entries_of_the_mods_it_takes() {
    let playground = Playground::new();
    let instance = playground.instance("theirs").await;
    let game = instance.game_folder();
    put(&game.join("mods/extra.jar"), &jar("extra", "1"));
    put(&game.join("mods/off.jar.disabled"), &jar("off", "1"));
    put(&game.join("mods/both.jar"), &jar("both", "1"));
    put(&game.join("mods/both.jar.disabled"), &jar("both", "0"));
    put(&game.join("mods/own.jar"), &jar("own", "2"));
    let taken = index_entry(&game, "extra", "extra.jar");
    let kept = [
        index_entry(&game, "off", "off.jar"),
        index_entry(&game, "both", "both.jar"),
        index_entry(&game, "own", "own.jar"),
        index_entry(&game, "gone-before", "gone.jar"),
    ];

    let replace = PlayAnswers {
        own_files: Some(OwnFilesAnswer::Replace),
        ..PlayAnswers::default()
    };
    let PlayOutcome::Launched {
        backup: Some(backup),
        ..
    } = playground.play(&instance, replace).await
    else {
        panic!("their files go to a backup");
    };

    assert!(!taken.exists());
    assert!(backup.join("mods/.index/extra.pw.toml").is_file());
    for entry in &kept {
        assert!(entry.is_file(), "{}", entry.display());
    }

    std::fs::remove_file(playground.project.path("jars/own.jar")).expect("removed");
    playground.project.write(
        "mcman.kdl",
        &MANIFEST.replace("use file \"jars/own.jar\"", ""),
    );
    assert!(is_launched(
        &playground.play(&instance, PlayAnswers::default()).await
    ));

    assert!(!game.join("mods/own.jar").exists());
    let [off, both, own, gone_before] = kept;
    assert!(!own.exists());
    for entry in [off, both, gone_before] {
        assert!(entry.is_file(), "{}", entry.display());
    }
}

#[tokio::test]
async fn replacing_moves_their_files_to_a_backup() {
    let playground = Playground::new();
    let instance = playground.instance("theirs").await;
    with_own_files(&instance);
    let game = instance.game_folder();

    let replace = PlayAnswers {
        own_files: Some(OwnFilesAnswer::Replace),
        ..PlayAnswers::default()
    };
    let PlayOutcome::Launched {
        backup: Some(backup),
        ..
    } = playground.play(&instance, replace).await
    else {
        panic!("it was told to replace");
    };

    assert!(backup.starts_with(instance.folder.join("mcman-backups")));
    for file in [
        "mods/extra.jar",
        "mods/own-old.jar",
        "config/theirs.toml",
        "config/a.toml",
    ] {
        assert!(backup.join(file).is_file(), "{file} is kept");
    }
    assert!(!game.join("mods/extra.jar").exists());
    assert!(!game.join("config/theirs.toml").exists());
    assert!(game.join("mods/own.jar").is_file());
    assert_eq!(
        std::fs::read_to_string(game.join("config/a.toml")).expect("the pack's"),
        "a=1\n"
    );
    assert_untouched(&game);
    let found = playground.changes(&instance, &ChangeCache::default()).await;
    assert!(found
        .changes
        .iter()
        .all(|change| !change.path.starts_with("mods")));
}

#[tokio::test]
async fn a_build_that_would_undo_changes_shows_them_first() {
    let playground = Playground::new();
    let instance = playground.instance("pack").await;
    let game = instance.game_folder();
    assert!(is_launched(
        &playground.play(&instance, PlayAnswers::default()).await
    ));

    put(&game.join("mods/extra.jar"), &jar("extra", "1"));
    put(&game.join("config/a.toml"), b"a=2\nb=3\n");
    put(&game.join("config/made/x.toml"), b"x");
    assert!(is_launched(
        &playground.play(&instance, PlayAnswers::default()).await
    ));
    assert_eq!(playground.launched(2).await.len(), 2);

    std::fs::remove_file(game.join("mods/own.jar")).expect("removed");
    let PlayOutcome::AskAboutChanges(found) =
        playground.play(&instance, PlayAnswers::default()).await
    else {
        panic!("building would bring the mod back");
    };
    assert!(!game.join("mods/own.jar").exists());
    let of = |path: &str| {
        found
            .changes
            .iter()
            .find(|change| change.path == path)
            .expect("listed")
    };
    assert_eq!(of("mods/own.jar").display_name, "own");
    assert_eq!(of("mods/extra.jar").new_version.as_deref(), Some("1"));
    assert_eq!(of("config/a.toml").changed_lines, Some(2));

    let removal = found
        .named(&["mods/own.jar".to_owned()])
        .expect("it is listed");
    apply_changes(
        &playground.context().await,
        &playground.loaded().await,
        &found,
        &removal,
    )
    .await
    .expect("pulled");
    assert!(!playground.project.read("mcman.kdl").contains("own.jar"));
    assert!(is_launched(
        &playground.play(&instance, PlayAnswers::default()).await
    ));
    assert!(!game.join("mods/own.jar").exists());
}

#[tokio::test]
async fn a_deleted_mod_is_not_brought_back_by_an_update_of_the_pack() {
    let playground = Playground::new();
    let instance = playground.instance("pack").await;
    let game = instance.game_folder();
    assert!(is_launched(
        &playground.play(&instance, PlayAnswers::default()).await
    ));
    std::fs::remove_file(game.join("mods/own.jar")).expect("removed");
    put(&playground.project.path("jars/own-3.jar"), &jar("own", "3"));
    playground
        .project
        .write("mcman.kdl", &MANIFEST.replace("own.jar", "own-3.jar"));

    let outcome = playground.play(&instance, PlayAnswers::default()).await;

    assert!(!game.join("mods/own-3.jar").exists());
    let PlayOutcome::AskAboutChanges(found) = outcome else {
        panic!("building would bring the mod back");
    };
    let listed = lines(&found.changes);
    assert!(
        listed
            .iter()
            .any(|line| line.starts_with("removed mods/own.jar: remove own-3.jar")),
        "{listed:?}"
    );
}

#[tokio::test]
async fn building_over_changes_has_to_be_asked_for() {
    let playground = Playground::new();
    let instance = playground.instance("pack").await;
    let game = instance.game_folder();
    assert!(is_launched(
        &playground.play(&instance, PlayAnswers::default()).await
    ));
    std::fs::remove_file(game.join("mods/own.jar")).expect("removed");

    let anyway = PlayAnswers {
        build_over_changes: true,
        ..PlayAnswers::default()
    };
    assert!(is_launched(&playground.play(&instance, anyway).await));

    assert!(game.join("mods/own.jar").is_file());
}

#[tokio::test]
async fn an_unchanged_jar_is_looked_up_once() {
    let playground = Playground::new();
    let instance = playground.instance("pack").await;
    assert!(is_launched(
        &playground.play(&instance, PlayAnswers::default()).await
    ));
    put(
        &instance.game_folder().join("mods/extra.jar"),
        &jar("extra", "1"),
    );
    let cache = ChangeCache::default();

    let first = lines(&playground.changes(&instance, &cache).await.changes);
    let second = lines(&playground.changes(&instance, &cache).await.changes);

    assert_eq!(first, second);
    let lookups = playground
        .modrinth
        .requests()
        .iter()
        .filter(|request| request.contains("version_files"))
        .count();
    assert_eq!(lookups, 1);
}

#[tokio::test]
async fn a_running_game_is_not_built_over() {
    let playground = Playground::new();
    let instance = playground.instance("pack").await;
    let folder = TempDir::new().expect("a temp dir");
    let java = folder.path().join("java");
    std::os::unix::fs::symlink("/bin/bash", &java).expect("links");
    let mut game = Command::new(&java)
        .args(["-c", "echo ready; while :; do sleep 0.05; done", "--"])
        .arg(format!(
            "-Djava.library.path={}",
            instance.folder.join("natives").display()
        ))
        .stdout(Stdio::piped())
        .spawn()
        .expect("starts");
    let mut ready = [0; 6];
    std::io::Read::read_exact(game.stdout.as_mut().expect("piped"), &mut ready).expect("is ready");

    let outcome = playground.play(&instance, PlayAnswers::default()).await;
    let pid = game.id();
    game.kill().expect("stops the dummy");
    game.wait().expect("reaped");

    assert!(matches!(outcome, PlayOutcome::AlreadyRunning(running) if running.pid == pid));
    assert!(!instance.game_folder().join("mods/own.jar").exists());
}

#[tokio::test]
async fn only_client_targets_are_played() {
    let playground = Playground::new();
    playground
        .project
        .write("mcman.kdl", &MANIFEST.replace("type=client", "type=server"));

    let refused = PlayTarget::resolve(
        &playground.context().await,
        &playground.loaded().await,
        "client",
        &TaskReporter::open(),
    )
    .await
    .expect_err("a server is not played");

    assert!(refused.to_string().contains("server target"), "{refused}");
}
