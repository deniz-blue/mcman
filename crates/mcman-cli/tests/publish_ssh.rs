#![cfg(unix)]

mod common;

use std::{
    net::{TcpListener, TcpStream},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    thread::sleep,
    time::Duration,
};

use common::mcman_with_store;
use tempfile::TempDir;

const SFTP_SERVER: &str = "/usr/lib/openssh/sftp-server";

struct Server {
    folder: TempDir,
    sshd: Child,
}

fn make_keys(folder: &Path) {
    for key in ["host_key", "key"] {
        let made = Command::new("ssh-keygen")
            .args(["-q", "-t", "ed25519", "-N", "", "-f"])
            .arg(folder.join(key))
            .status()
            .expect("ssh-keygen runs");
        assert!(made.success());
    }
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("a free port")
        .port()
}

fn write_programs(folder: &Path) {
    let at = |name: &str| folder.join(name).display().to_string();
    let program = |name: &str, script: &str| {
        write(&folder.join(name), script);
        std::fs::set_permissions(folder.join(name), std::fs::Permissions::from_mode(0o755))
            .expect("can run");
    };

    std::fs::create_dir(folder.join("home")).expect("a folder");
    write(&folder.join("uploads_end_after"), "1000000000");
    program(
        "sftp",
        &format!(
            "#!/bin/sh\nstdbuf -o0 head -c \"$(cat {})\" | {SFTP_SERVER} -d {}\n",
            at("uploads_end_after"),
            at("home")
        ),
    );
    program(
        "bin/ssh",
        &format!(
            "#!/bin/sh\nexec /usr/bin/ssh -F {} \"$@\"\n",
            at("ssh_config")
        ),
    );
}

fn write_settings(folder: &Path, port: u16) {
    let at = |name: &str| folder.join(name).display().to_string();
    let settings = |name: &str, contents: &str| write(&folder.join(name), contents);

    std::fs::copy(folder.join("key.pub"), folder.join("authorized")).expect("copies the key");
    settings(
        "sshd_config",
        &format!(
            "Port {port}\nListenAddress 127.0.0.1\nHostKey {}\nAuthorizedKeysFile {}\n\
             PidFile {}\nUsePAM no\nStrictModes no\nPasswordAuthentication no\n\
             KbdInteractiveAuthentication no\nSubsystem sftp {}\n",
            at("host_key"),
            at("authorized"),
            at("sshd.pid"),
            at("sftp"),
        ),
    );
    let host_key = std::fs::read_to_string(folder.join("host_key.pub")).expect("a key");
    settings("known_hosts", &format!("[127.0.0.1]:{port} {host_key}"));
    settings(
        "ssh_config",
        &format!(
            "Host server\n  HostName 127.0.0.1\n  Port {port}\n  IdentityFile {}\n  \
             IdentitiesOnly yes\n  UserKnownHostsFile {}\n  GlobalKnownHostsFile /dev/null\n  \
             StrictHostKeyChecking no\n",
            at("key"),
            at("known_hosts"),
        ),
    );
}

fn wait_until_listening(port: u16) {
    for _ in 0..100 {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return;
        }
        sleep(Duration::from_millis(50));
    }
    panic!("sshd did not start listening");
}

impl Server {
    fn start() -> Self {
        let folder = TempDir::new().expect("a temp dir");
        make_keys(folder.path());
        let port = free_port();
        write_programs(folder.path());
        write_settings(folder.path(), port);
        let at = |name: &str| folder.path().join(name).display().to_string();
        let sshd = Command::new("/usr/sbin/sshd")
            .args(["-D", "-e", "-f", &at("sshd_config")])
            .stderr(Stdio::null())
            .spawn()
            .expect("sshd starts");
        let server = Self { folder, sshd };
        wait_until_listening(port);

        server
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.folder.path().join("files").join(relative)
    }

    fn write(&self, relative: &str, contents: &str) {
        write(&self.path(relative), contents);
    }

    fn read(&self, relative: &str) -> String {
        std::fs::read_to_string(self.path(relative)).expect("reads the file")
    }

    fn address(&self) -> String {
        format!("ssh://server{}", self.path("mc").display())
    }

    fn let_uploads_end_after(&self, bytes: u64) {
        write(
            &self.folder.path().join("uploads_end_after"),
            &bytes.to_string(),
        );
    }

    fn forget_the_host_key(&self) {
        write(&self.folder.path().join("known_hosts"), "");
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.sshd.kill();
        let _ = self.sshd.wait();
    }
}

fn write(path: &Path, contents: &str) {
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("makes the folder");
    std::fs::write(path, contents).expect("writes the file");
}

struct Project {
    folder: TempDir,
    store: TempDir,
}

impl Project {
    fn with(manifest: &str) -> Self {
        let project = Self {
            folder: TempDir::new().expect("a temp dir"),
            store: TempDir::new().expect("a temp dir"),
        };
        project.write("mcman.kdl", manifest);
        project
    }

    fn write(&self, relative: &str, contents: &str) {
        write(&self.folder.path().join(relative), contents);
    }

    fn run(&self, server: &Server, arguments: &[&str]) -> Output {
        mcman_with_store(self.folder.path(), self.store.path(), |command| {
            let path = std::env::var_os("PATH").unwrap_or_default();
            let bin = server.folder.path().join("bin");
            let paths = std::iter::once(bin).chain(std::env::split_paths(&path));
            command
                .env("PATH", std::env::join_paths(paths).expect("a path"))
                .args(arguments);
        })
    }

    fn publish(&self, server: &Server) -> String {
        let output = self.run(server, &["publish", "smp", &server.address(), "--yes"]);
        let said = said(&output);
        assert!(output.status.success(), "{said}");
        said
    }
}

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

const MANIFEST: &str = r#"
use file "./options.txt"
dir mods {
    use file "./a.jar"
    use file "./b.jar"
}
target smp path="./smp"
"#;

fn pack() -> Project {
    let project = Project::with(MANIFEST);
    project.write("options.txt", "fov:90");
    project.write("a.jar", "a one");
    project.write("b.jar", "b one");
    project
}

#[test]
#[ignore = "starts an sshd"]
fn a_first_publish_uploads_the_target_and_a_second_has_nothing_to_do() {
    let (server, project) = (Server::start(), pack());

    let first = project.publish(&server);
    let second = project.publish(&server);

    assert!(first.contains("new\n  mods/a.jar  5 B\n"), "{first}");
    assert_eq!(server.read("mc/options.txt"), "fov:90");
    assert_eq!(server.read("mc/mods/b.jar"), "b one");
    assert!(server.path("mc/.mcman.state.json").is_file());
    assert!(second.contains("is up to date"), "{second}");
}

#[test]
#[ignore = "starts an sshd"]
fn a_folder_after_a_tilde_is_published_into_the_home_folder() {
    let (server, project) = (Server::start(), pack());
    let address = "ssh://server/~/minecraft";

    let first = project.run(&server, &["publish", "smp", address, "--yes"]);
    let second = project.run(&server, &["publish", "smp", address, "--yes"]);

    assert!(first.status.success(), "{}", said(&first));
    let written = server.folder.path().join("home/minecraft/mods/a.jar");
    assert_eq!(std::fs::read_to_string(written).expect("the mod"), "a one");
    assert!(
        said(&second).contains("ssh://server/~/minecraft is up to date"),
        "{}",
        said(&second)
    );
}

#[test]
#[ignore = "starts an sshd"]
fn a_state_file_naming_a_file_outside_the_folder_is_refused() {
    let (server, project) = (Server::start(), pack());
    project.publish(&server);
    server.write("outside.jar", "b one");
    let state = server.read("mc/.mcman.state.json");
    project.write(
        "mcman.kdl",
        &MANIFEST.replace("    use file \"./b.jar\"\n", ""),
    );
    let absolute = server.path("outside.jar").display().to_string();

    for path in ["../outside.jar", &absolute, "..\\\\outside.jar"] {
        server.write("mc/.mcman.state.json", &state.replace("mods/b.jar", path));

        let output = project.run(&server, &["publish", "smp", &server.address(), "--yes"]);

        assert!(!output.status.success(), "{path}: {}", said(&output));
    }
    assert_eq!(server.read("outside.jar"), "b one");
    assert_eq!(server.read("mc/mods/b.jar"), "b one");
}

#[test]
#[ignore = "starts an sshd"]
fn a_server_that_was_there_before_keeps_its_world_and_its_files() {
    let (server, project) = (Server::start(), pack());
    server.write("mc/world/level.dat", "the world");
    server.write("mc/ops.json", "[]");
    server.write("mc/mods/own.jar", "mine");
    server.write("mc/options.txt", "fov:30");

    let said = project.publish(&server);

    assert!(
        said.contains("changed on the server\n  options.txt"),
        "{said}"
    );
    assert_eq!(server.read("mc/options.txt"), "fov:30");
    assert_eq!(server.read("mc/world/level.dat"), "the world");
    assert_eq!(server.read("mc/ops.json"), "[]");
    assert_eq!(server.read("mc/mods/own.jar"), "mine");
    assert_eq!(server.read("mc/mods/a.jar"), "a one");
}

#[test]
#[ignore = "starts an sshd"]
fn a_mod_taken_out_of_the_pack_is_removed_from_the_server() {
    let (server, project) = (Server::start(), pack());
    project.publish(&server);
    server.write("mc/mods/own.jar", "mine");
    project.write(
        "mcman.kdl",
        &MANIFEST.replace("    use file \"./b.jar\"\n", ""),
    );

    let said = project.publish(&server);

    assert!(said.contains("removed\n  mods/b.jar"), "{said}");
    assert!(!server.path("mc/mods/b.jar").exists());
    assert_eq!(server.read("mc/mods/own.jar"), "mine");
    assert_eq!(server.read("mc/mods/a.jar"), "a one");
}

#[test]
#[ignore = "starts an sshd"]
fn a_file_edited_on_the_server_is_not_overwritten_or_removed() {
    let (server, project) = (Server::start(), pack());
    project.publish(&server);
    server.write("mc/options.txt", "fov:30");
    server.write("mc/mods/b.jar", "b mine");
    project.write("options.txt", "fov:80");
    project.write("a.jar", "a two");
    project.write(
        "mcman.kdl",
        &MANIFEST.replace("    use file \"./b.jar\"\n", ""),
    );

    let said = project.publish(&server);

    assert!(
        said.contains("changed on the server\n  options.txt"),
        "{said}"
    );
    assert!(said.contains("left as they are\n  mods/b.jar"), "{said}");
    assert_eq!(server.read("mc/options.txt"), "fov:30");
    assert_eq!(server.read("mc/mods/b.jar"), "b mine");
    assert_eq!(server.read("mc/mods/a.jar"), "a two");
}

#[test]
#[ignore = "starts an sshd"]
fn the_manifest_says_whose_edit_wins_without_asking() {
    let server = Server::start();
    let project = Project::with(
        r#"
use file "./ours.txt" meta:overwrite=#true
use file "./theirs.txt" meta:overwrite=#false
target smp path="./smp" type=server
"#,
    );
    project.write("ours.txt", "one");
    project.write("theirs.txt", "one");
    project.publish(&server);
    server.write("mc/ours.txt", "edited");
    server.write("mc/theirs.txt", "edited");

    let said = project.publish(&server);

    assert!(!said.contains("changed on the server"), "{said}");
    assert_eq!(server.read("mc/ours.txt"), "one");
    assert_eq!(server.read("mc/theirs.txt"), "edited");
}

#[test]
#[ignore = "starts an sshd"]
fn a_publish_cut_off_halfway_can_be_run_again() {
    let (server, project) = (Server::start(), pack());
    let large = |letter: &str| letter.repeat(8_000_000);
    let change = |to: &str| {
        project.write("a.jar", &format!("a {to}"));
        project.write("b.jar", &large(to));
    };
    change("1");
    project.publish(&server);
    server.write("mc/world/level.dat", "the world");

    change("2");
    server.let_uploads_end_after(4_000_000);
    let cut_off = project.run(&server, &["publish", "smp", &server.address(), "--yes"]);
    assert!(!cut_off.status.success(), "{}", said(&cut_off));
    assert_eq!(server.read("mc/mods/a.jar"), "a 2", "{}", said(&cut_off));
    assert_eq!(server.read("mc/mods/b.jar"), large("1"));

    server.let_uploads_end_after(1_000_000_000);
    change("3");
    let again = project.publish(&server);

    assert!(!again.contains("changed on the server"), "{again}");
    assert_eq!(server.read("mc/mods/a.jar"), "a 3");
    assert_eq!(server.read("mc/mods/b.jar"), large("3"));
    assert_eq!(server.read("mc/world/level.dat"), "the world");
    let mods = std::fs::read_dir(server.path("mc/mods")).expect("the mods");
    assert_eq!(mods.count(), 2);
}

#[test]
#[ignore = "starts an sshd"]
fn a_dry_run_and_a_publish_nobody_can_answer_change_nothing() {
    let (server, project) = (Server::start(), pack());

    let dry = project.run(&server, &["publish", "smp", &server.address(), "--dry-run"]);
    let unanswerable = project.run(&server, &["publish", "smp", &server.address()]);

    assert!(dry.status.success(), "{}", said(&dry));
    assert!(said(&dry).contains("mods/a.jar"), "{}", said(&dry));
    assert!(!unanswerable.status.success());
    assert!(
        said(&unanswerable).contains("--yes"),
        "{}",
        said(&unanswerable)
    );
    assert!(!server.path("mc").exists());
}

#[test]
#[ignore = "starts an sshd"]
fn a_host_key_nobody_accepted_is_refused_whatever_the_ssh_config_says() {
    let (server, project) = (Server::start(), pack());
    server.forget_the_host_key();

    let output = project.run(&server, &["publish", "smp", &server.address(), "--yes"]);

    assert!(!output.status.success());
    assert!(
        said(&output).contains("Host key verification failed"),
        "{}",
        said(&output)
    );
    assert!(!server.path("mc").exists());
}

#[test]
fn a_password_in_the_address_is_refused_without_being_repeated() {
    let project = pack();

    let output = mcman_with_store(project.folder.path(), project.store.path(), |command| {
        command.args(["publish", "smp", "ssh://me:hunter2@host/srv", "--yes"]);
    });

    let said = said(&output);
    assert!(!output.status.success());
    assert!(said.contains("no password"), "{said}");
    assert!(!said.contains("hunter2"), "{said}");
}
