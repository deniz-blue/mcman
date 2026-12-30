#![cfg(unix)]

mod common;

use common::ftp::{compared, publish, with_causes, FtpServer, Sabotage, PASSWORD};
use mcman_output::TaskReporter;
use mcman_publish::upload::RemoteServer;
use mcman_resolve::context::Credentials;
use mcman_test_support::scratch_project::ScratchProject;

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
    server.sabotage(Some(Sabotage::CutShort {
        file: "b.jar.mcman-upload",
        kept: 100_000,
        then_hang_up: true,
    }));
    publish(&project, &server.address("ftp"), PASSWORD)
        .await
        .expect_err("cut off");
    assert_eq!(server.read("mc/mods/a.jar"), "a 2");
    assert_eq!(server.read("mc/mods/b.jar"), large("1"));

    server.sabotage(None);
    change("3");
    let again = published(&project, &server).await;

    assert!(again.changed_there.is_empty(), "{again:?}");
    assert_eq!(server.read("mc/mods/a.jar"), "a 3");
    assert_eq!(server.read("mc/mods/b.jar"), large("3"));
    assert_eq!(server.read("mc/world/level.dat"), "the world");
    let mods = std::fs::read_dir(server.path("mc/mods")).expect("the mods");
    assert_eq!(mods.count(), 2);
}

#[tokio::test]
async fn a_file_that_arrives_short_is_not_put_in_place() {
    let (server, project) = (FtpServer::start(None), pack());
    published(&project, &server).await;
    project.write("b.jar", "b two");
    server.sabotage(Some(Sabotage::CutShort {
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
async fn ftp_without_a_password_needs_someone_to_ask_for_it() {
    let server = FtpServer::start(None);
    let address = server.address("ftp").parse().expect("an address");

    let error = RemoteServer::connect(address, &Credentials::default(), None)
        .await
        .err()
        .expect("refused");

    assert!(with_causes(&error).contains("FTP_PASSWORD"), "{error:?}");
}

#[tokio::test]
async fn a_password_that_is_already_set_is_used_without_asking() {
    let server = FtpServer::start(None);
    let set = |password: &str| Credentials {
        ftp_password: Some(password.to_owned()),
        ..Credentials::default()
    };
    let address = || server.address("ftp").parse().expect("an address");
    let asked = |_: &str| panic!("asked for the password");

    let with_a_terminal = RemoteServer::connect(address(), &set(PASSWORD), Some(&asked)).await;
    let without_one = RemoteServer::connect(address(), &set(PASSWORD), None).await;
    let wrong = RemoteServer::connect(address(), &set("letmein"), None)
        .await
        .err()
        .expect("refused");

    assert!(with_a_terminal.is_ok());
    assert!(without_one.is_ok());
    let said = with_causes(&wrong);
    assert!(said.contains("`FTP_PASSWORD`"), "{said}");
    assert!(!said.contains("letmein"), "{said}");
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

#[tokio::test]
async fn a_file_the_server_will_not_size_is_not_taken_for_missing() {
    let (server, project) = (FtpServer::start(None), pack());
    server.write("mc/options.txt", "fov:30");
    server.sabotage(Some(Sabotage::RefuseSize {
        file: "options.txt",
    }));

    let error = publish(&project, &server.address("ftp"), PASSWORD)
        .await
        .expect_err("cannot tell what is there");

    assert!(with_causes(&error).contains("gives no size"), "{error:?}");
    assert_eq!(server.read("mc/options.txt"), "fov:30");
    assert!(!server.path("mc/mods").exists());
}

#[tokio::test]
async fn a_state_file_the_server_will_not_size_is_not_taken_for_a_first_publish() {
    let (server, project) = (FtpServer::start(None), pack());
    published(&project, &server).await;
    project.write("a.jar", "a two");
    server.sabotage(Some(Sabotage::RefuseSize {
        file: ".mcman.state.json",
    }));

    let error = publish(&project, &server.address("ftp"), PASSWORD)
        .await
        .expect_err("cannot read the state file");

    assert!(with_causes(&error).contains("gives no size"), "{error:?}");
    assert_eq!(server.read("mc/mods/a.jar"), "a one");
}

#[tokio::test]
async fn a_folder_that_cannot_be_listed_does_not_pass_for_an_empty_one() {
    let (server, project) = (FtpServer::start(None), pack());
    published(&project, &server).await;
    project.write("c.jar", "c one");
    project.write(
        "mcman.kdl",
        &MANIFEST.replace("dir mods {", "dir mods {\n    use file \"./c.jar\""),
    );
    server.sabotage(Some(Sabotage::RefuseListing { folder: "mods" }));

    let error = publish(&project, &server.address("ftp"), PASSWORD)
        .await
        .expect_err("cannot tell what is there");

    assert!(with_causes(&error).contains("will not list"), "{error:?}");
    assert!(!server.path("mc/mods/c.jar").exists());
}

#[tokio::test]
async fn a_server_that_will_not_rename_onto_a_file_still_gets_changes() {
    let (server, project) = (FtpServer::start(None), pack());
    published(&project, &server).await;
    project.write("a.jar", "a two");
    server.sabotage(Some(Sabotage::RefuseRenameOntoAFile));

    published(&project, &server).await;

    assert_eq!(server.read("mc/mods/a.jar"), "a two");
    assert!(!server.path("mc/mods/a.jar.mcman-upload").exists());
}

#[tokio::test]
async fn a_connection_lost_at_the_rename_leaves_the_old_file() {
    let (server, project) = (FtpServer::start(None), pack());
    published(&project, &server).await;
    project.write("a.jar", "a two");
    server.sabotage(Some(Sabotage::HangUpOnRename { file: "a.jar" }));

    publish(&project, &server.address("ftp"), PASSWORD)
        .await
        .expect_err("cut off");

    assert_eq!(server.read("mc/mods/a.jar"), "a one");
    server.sabotage(None);
    published(&project, &server).await;
    assert_eq!(server.read("mc/mods/a.jar"), "a two");
}

#[tokio::test]
async fn a_connection_lost_while_the_question_waits_says_to_run_it_again() {
    let (server, project) = (FtpServer::start(None), pack());
    let (context, upload) = compared(
        &project,
        server.address("ftp").parse().expect("an address"),
        PASSWORD,
    )
    .await
    .expect("compares");
    server.hang_up();

    let error = upload
        .run(&context, &TaskReporter::silent())
        .await
        .expect_err("the server is gone");

    assert!(
        with_causes(&error).contains("same command again"),
        "{error:?}"
    );
}
