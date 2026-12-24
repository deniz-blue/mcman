#![cfg(unix)]

use std::{
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    process::Command,
    thread::sleep,
    time::{Duration, Instant},
};

use mcman_mmc::{Instance, LaunchProgress, Launcher, PendingLaunch};
use tempfile::TempDir;

const QUIET_LIMIT: Duration = Duration::from_millis(600);

const STAY_QUIET: &str = "exec {never}<> <(:)\nread -t 30 -u \"$never\"\n";
const STAY_BUSY: &str = "while ((SECONDS < 30)); do :; done\n";
const SAY_THE_GAME_STARTS: &str = "printf '[General]\\nname=x\\nlastLaunchTime=5\\n' \
     > \"$dir/pack/instance.new\"\nmv \"$dir/pack/instance.new\" \"$dir/pack/instance.cfg\"\n";

struct FakeLauncher {
    folder: TempDir,
    instance: Instance,
}

impl FakeLauncher {
    fn that(does: &str) -> Self {
        let folder = TempDir::new().expect("a temp dir");
        std::fs::create_dir(folder.path().join("pack")).expect("an instance");
        std::fs::write(folder.path().join("pack/instance.cfg"), "name=x\n").expect("writes");
        std::os::unix::fs::symlink("/bin/bash", folder.path().join("java")).expect("links");
        let program = folder.path().join("fake-launcher");
        let script = format!("#!/bin/bash\ndir=\"${{0%/*}}\"\necho $$ > \"$dir/pid\"\n{does}");
        std::fs::write(&program, script).expect("writes");
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).expect("runs");
        let instance = Instance::read(&folder.path().join("pack")).expect("reads");

        Self { folder, instance }
    }

    fn program(&self) -> PathBuf {
        self.folder.path().join("fake-launcher")
    }

    fn launch(&self) -> PendingLaunch {
        let launcher = Launcher::with_data_folder(self.program().as_os_str(), self.folder.path());

        launcher.launch(&self.instance).expect("starts")
    }
}

impl Drop for FakeLauncher {
    fn drop(&mut self) {
        if let Ok(pid) = std::fs::read_to_string(self.folder.path().join("pid")) {
            let _ = Command::new("kill")
                .args(["-KILL", "--", &format!("-{}", pid.trim())])
                .stderr(std::process::Stdio::null())
                .status();
        }
    }
}

fn watch(pending: &mut PendingLaunch, at_most: Duration) -> LaunchProgress {
    let began = Instant::now();
    loop {
        let progress = pending.progress(QUIET_LIMIT).expect("looks");
        if progress != LaunchProgress::Preparing || began.elapsed() >= at_most {
            return progress;
        }
        sleep(Duration::from_millis(50));
    }
}

#[tokio::test]
async fn a_launcher_that_goes_quiet_has_no_game_coming() {
    let fake = FakeLauncher::that(STAY_QUIET);
    let mut pending = fake.launch();
    let began = Instant::now();

    let progress = watch(&mut pending, Duration::from_secs(10));

    assert_eq!(progress, LaunchProgress::NoGameComing);
    assert!(began.elapsed() >= QUIET_LIMIT);
}

#[tokio::test]
async fn a_launcher_at_work_is_waited_for() {
    let fake = FakeLauncher::that(STAY_BUSY);
    let mut pending = fake.launch();

    let progress = watch(&mut pending, QUIET_LIMIT * 4);

    assert_eq!(progress, LaunchProgress::Preparing);
}

#[tokio::test]
async fn work_done_by_a_step_of_the_launcher_counts() {
    let fake = FakeLauncher::that(&format!("bash -c '{STAY_BUSY}' &\n{STAY_QUIET}"));
    let mut pending = fake.launch();

    let progress = watch(&mut pending, QUIET_LIMIT * 4);

    assert_eq!(progress, LaunchProgress::Preparing);
}

#[tokio::test]
async fn another_game_being_played_is_not_work_of_the_launcher() {
    let fake = FakeLauncher::that(&format!(
        "\"$dir/java\" -c '{STAY_BUSY}' -- -Djava.library.path=\"$dir/other/natives\" &\n\
         {STAY_QUIET}"
    ));
    let mut pending = fake.launch();

    let progress = watch(&mut pending, Duration::from_secs(10));

    assert_eq!(progress, LaunchProgress::NoGameComing);
}

#[tokio::test]
async fn a_game_that_started_and_is_gone_is_not_waited_for() {
    let fake = FakeLauncher::that(&format!("{SAY_THE_GAME_STARTS}{STAY_BUSY}"));
    let mut pending = fake.launch();

    let progress = watch(&mut pending, Duration::from_secs(10));

    assert_eq!(progress, LaunchProgress::NoGameComing);
}

#[tokio::test]
async fn the_game_is_found_once_it_runs() {
    let fake = FakeLauncher::that(&format!(
        "\"$dir/java\" -c '{STAY_BUSY}' -- -Djava.library.path=\"$dir/pack/natives\" &\n\
         {SAY_THE_GAME_STARTS}{STAY_QUIET}"
    ));
    let mut pending = fake.launch();

    let progress = watch(&mut pending, Duration::from_secs(10));

    assert!(
        matches!(progress, LaunchProgress::GameRunning(_)),
        "{progress:?}"
    );
}

#[tokio::test]
async fn a_launcher_that_closes_is_not_waited_for() {
    let fake = FakeLauncher::that("exit 0\n");
    let mut pending = fake.launch();

    let progress = watch(&mut pending, Duration::from_secs(10));

    assert_eq!(progress, LaunchProgress::LauncherClosed);
}
