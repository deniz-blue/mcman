#![cfg(unix)]

mod common;

use common::{
    ftp::{publish, with_causes, FtpServer, Sabotage, PASSWORD},
    ScratchProject,
};
use mcman_ops::publish::Server;

const MANIFEST: &str = r#"
use file "./options.txt"
dir config {
    dir extra {
        use file "./extra.toml"
    }
}
dir mods {
    use file "./a.jar"
    use file "./b.jar"
}
target smp path="./smp"
"#;

fn pack() -> ScratchProject {
    let project = ScratchProject::new(MANIFEST);
    project.write("options.txt", "fov:90");
    project.write("extra.toml", "on = true");
    project.write("a.jar", "a one");
    project.write("b.jar", "b one");
    project
}

async fn published(project: &ScratchProject, server: &FtpServer) -> common::ftp::Published {
    publish(project, &server.address("ftp"), PASSWORD)
        .await
        .expect("publishes")
}

#[tokio::test]
async fn a_server_that_was_there_before_keeps_its_world_and_its_files() {
    let (server, project) = (FtpServer::start(None), pack());
    server.write("mc/world/level.dat", "the world");
    server.write("mc/ops.json", "[]");
    server.write("mc/mods/own.jar", "mine");
    server.write("mc/options.txt", "fov:30");

    let first = published(&project, &server).await;
    let second = published(&project, &server).await;

    assert!(first.unencrypted);
    assert_eq!(first.changed_there, ["options.txt"]);
    assert_eq!(server.read("mc/options.txt"), "fov:30");
    assert_eq!(server.read("mc/world/level.dat"), "the world");
    assert_eq!(server.read("mc/ops.json"), "[]");
    assert_eq!(server.read("mc/mods/own.jar"), "mine");
    assert_eq!(server.read("mc/mods/a.jar"), "a one");
    assert_eq!(server.read("mc/config/extra/extra.toml"), "on = true");
    assert!(second.up_to_date, "{second:?}");
}

#[tokio::test]
async fn only_unedited_files_taken_out_of_the_pack_are_removed() {
    let (server, project) = (FtpServer::start(None), pack());
    published(&project, &server).await;
    server.write("mc/options.txt", "fov:30");
    server.write("mc/mods/b.jar", "b mine");
    server.write("mc/mods/own.jar", "mine");
    project.write("options.txt", "fov:80");
    project.write("a.jar", "a two");
    project.write(
        "mcman.kdl",
        "use file \"./options.txt\"\ndir mods { use file \"./a.jar\"; }\ntarget smp path=\"./smp\"\n",
    );

    let said = published(&project, &server).await;

    assert_eq!(said.changed_there, ["options.txt"]);
    assert_eq!(said.removed, ["config/extra/extra.toml"]);
    assert_eq!(said.left_alone, ["mods/b.jar"]);
    assert!(!server.path("mc/config").exists());
    assert_eq!(server.read("mc/options.txt"), "fov:30");
    assert_eq!(server.read("mc/mods/a.jar"), "a two");
    assert_eq!(server.read("mc/mods/b.jar"), "b mine");
    assert_eq!(server.read("mc/mods/own.jar"), "mine");
}

#[tokio::test]
async fn a_publish_cut_off_halfway_can_be_run_again() {
    let (server, project) = (FtpServer::start(None), pack());
    let large = |letter: &str| letter.repeat(400_000);
    let change = |to: &str| {
        project.write("a.jar", &format!("a {to}"));
        project.write("b.jar", &large(to));
    };
    change("1");
    published(&project, &server).await;
    server.write("mc/world/level.dat", "the world");

    change("2");
    server.sabotage(Some(Sabotage {
        file: "b.jar.mcman-upload",
        kept: 100_000,
        then_hang_up: true,
    }));
    publish(&project, &server.address("ftp"), PASSWORD)
        .await
        .expect_err("cut off");
    assert_eq!(server.read("mc/mods/a.jar"), "a 2");
    assert!(server.read("mc/mods/b.jar") == large("1"));

    server.sabotage(None);
    change("3");
    let again = published(&project, &server).await;

    assert!(again.changed_there.is_empty(), "{again:?}");
    assert_eq!(server.read("mc/mods/a.jar"), "a 3");
    assert!(server.read("mc/mods/b.jar") == large("3"));
    assert_eq!(server.read("mc/world/level.dat"), "the world");
    let mods = std::fs::read_dir(server.path("mc/mods")).expect("the mods");
    assert_eq!(mods.count(), 2);
}

#[tokio::test]
async fn a_file_that_arrives_short_is_not_put_in_place() {
    let (server, project) = (FtpServer::start(None), pack());
    published(&project, &server).await;
    project.write("b.jar", "b two");
    server.sabotage(Some(Sabotage {
        file: "b.jar.mcman-upload",
        kept: 3,
        then_hang_up: false,
    }));

    let error = publish(&project, &server.address("ftp"), PASSWORD)
        .await
        .expect_err("short");

    assert!(
        with_causes(&error).contains("3 of the 5 bytes"),
        "{error:?}"
    );
    assert_eq!(server.read("mc/mods/b.jar"), "b one");
}

#[tokio::test]
async fn a_wrong_password_is_refused_without_being_repeated() {
    let (server, project) = (FtpServer::start(None), pack());

    let error = publish(&project, &server.address("ftp"), "letmein")
        .await
        .expect_err("refused");

    let said = with_causes(&error);
    assert!(said.contains("refused the login"), "{said}");
    assert!(!said.contains("letmein"), "{said}");
    assert!(!server.path("mc").exists());
}

#[tokio::test]
async fn ftp_needs_someone_to_ask_for_the_password() {
    let server = FtpServer::start(None);

    let error = Server::connect(server.address("ftp").parse().expect("an address"), None)
        .await
        .err()
        .expect("refused");

    assert!(with_causes(&error).contains("terminal"), "{error:?}");
}

#[tokio::test]
async fn an_ftps_address_does_not_go_on_without_tls() {
    let (server, project) = (FtpServer::start(None), pack());

    let error = publish(&project, &server.address("ftps"), PASSWORD)
        .await
        .expect_err("refused");

    assert!(with_causes(&error).contains("offers no TLS"), "{error:?}");
    assert!(!server.path("mc").exists());
}

#[tokio::test]
async fn an_address_without_a_folder_publishes_where_the_login_starts() {
    let (server, project) = (FtpServer::start(None), pack());
    let address = server.address("ftp").replace("/mc", "/");

    publish(&project, &address, PASSWORD)
        .await
        .expect("publishes");
    let second = publish(&project, &address, PASSWORD)
        .await
        .expect("publishes");

    assert_eq!(server.read("mods/a.jar"), "a one");
    assert!(second.up_to_date, "{second:?}");
}
