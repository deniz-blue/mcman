#![cfg(unix)]

use std::{
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, SystemTime},
};

use mcman_mmc::{Instance, Stopped};
use tempfile::TempDir;

struct DummyGame(Child);

impl DummyGame {
    fn start(program: &Path, instance: &Path, on_term: &str) -> Self {
        let script = format!("trap '{on_term}' TERM; echo ready; while :; do sleep 0.05; done");
        let mut child = Command::new(program)
            .args(["-c", &script, "--"])
            .arg(format!(
                "-Djava.library.path={}",
                instance.join("natives").display()
            ))
            .stdout(Stdio::piped())
            .spawn()
            .expect("starts");
        let mut ready = [0; 6];
        std::io::Read::read_exact(child.stdout.as_mut().expect("piped"), &mut ready)
            .expect("is ready");

        Self(child)
    }

    fn is_running(&mut self) -> bool {
        self.0.try_wait().expect("can be asked").is_none()
    }
}

impl Drop for DummyGame {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Games {
    folder: TempDir,
    java: PathBuf,
}

impl Games {
    fn new() -> Self {
        let folder = TempDir::new().expect("a temp dir");
        let java = folder.path().join("java");
        std::os::unix::fs::symlink("/bin/bash", &java).expect("links");

        Self { folder, java }
    }

    fn instance(&self, name: &str) -> Instance {
        let folder = self.folder.path().join(name);
        std::fs::create_dir(&folder).expect("a directory");
        std::fs::write(folder.join("instance.cfg"), "name=x\n").expect("writes");

        Instance::read(&folder).expect("reads")
    }
}

#[tokio::test]
async fn only_the_game_of_that_instance_is_found_and_stopped() {
    let games = Games::new();
    let (mine, other, idle) = (
        games.instance("mine"),
        games.instance("mine 2"),
        games.instance("idle"),
    );
    let before = SystemTime::now() - Duration::from_secs(2);
    let mut my_game = DummyGame::start(&games.java, &mine.folder, "exit 0");
    let mut other_game = DummyGame::start(&games.java, &other.folder, "exit 0");
    let mut not_java = DummyGame::start(Path::new("/bin/bash"), &idle.folder, "exit 0");

    let found = mine.running_game().expect("looks").expect("is running");

    assert_eq!(found.pid, my_game.0.id());
    assert!(found.started >= before && found.started <= SystemTime::now());
    assert_eq!(idle.running_game().expect("looks"), None);
    assert_eq!(
        found.stop(Duration::from_secs(10)).await.expect("stops"),
        Stopped::Normally
    );
    assert!(!my_game.is_running());
    assert!(other_game.is_running());
    assert!(not_java.is_running());
    assert_eq!(mine.running_game().expect("looks"), None);
    assert_eq!(
        found.stop(Duration::from_secs(1)).await.expect("is gone"),
        Stopped::Normally
    );
}

#[tokio::test]
async fn a_game_that_will_not_stop_is_forced_after_the_wait() {
    let games = Games::new();
    let stuck = games.instance("stuck");
    let mut game = DummyGame::start(&games.java, &stuck.folder, "");
    let found = stuck.running_game().expect("looks").expect("is running");
    let asked = std::time::Instant::now();

    let stopped = found.stop(Duration::from_millis(500)).await.expect("stops");

    assert_eq!(stopped, Stopped::Forced);
    assert!(asked.elapsed() >= Duration::from_millis(500));
    assert!(!game.is_running());
}
