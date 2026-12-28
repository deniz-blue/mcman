mod common;

use std::process::Command;

use common::{
    recording_server::{Received, RecordingServer},
    ScratchProject,
};
use mcman_ops::{
    project::{build, BuiltTarget, Project, TargetSelection},
    publish::{previous_release_tag, Channel, PendingRelease, ReleasePage},
    resolve::LockfileReuse,
};
use mcman_output::TaskReporter;

const MANIFEST: &str = r#"
platform minecraft version="1.21.1"
platform fabric loader="0.16.0"
meta name="Neko" version="1.2.0"
use file "./options.txt"
target pack path="./out" type=mrpack
"#;

const MODRINTH_TOKEN: &str = "mrp_not_a_real_token";

fn pack() -> ScratchProject {
    let project = ScratchProject::new(MANIFEST);
    project.write("options.txt", "fov:90");
    project
}

fn modrinth(kind: &str, versions: &[&str]) -> (u16, String) {
    let ids: Vec<String> = versions.iter().map(|id| format!("\"{id}\"")).collect();

    (
        200,
        format!(
            r#"{{"id":"AAAA","slug":"neko","project_type":"{kind}","title":"Neko","description":"","client_side":"required","server_side":"optional","game_versions":[],"loaders":[],"versions":[{}]}}"#,
            ids.join(",")
        ),
    )
}

fn modrinth_versions(numbers: &[&str]) -> (u16, String) {
    let versions: Vec<String> = numbers
        .iter()
        .map(|number| {
            format!(
                r#"{{"id":"v{number}","project_id":"AAAA","name":"Neko {number}","version_number":"{number}","version_type":"release","date_published":"2026-01-01T00:00:00Z","game_versions":[],"loaders":[],"files":[],"dependencies":[]}}"#
            )
        })
        .collect();

    (200, format!("[{}]", versions.join(",")))
}

fn empty_modrinth_project(posted: (u16, &'static str)) -> RecordingServer {
    RecordingServer::start(move |line| match line {
        "GET /v2/project/neko" => modrinth("modpack", &["v1.1.0"]),
        "GET /v2/project/AAAA/version" => modrinth_versions(&["1.1.0"]),
        "POST /v2/version" => (posted.0, posted.1.to_owned()),
        _ => (404, String::new()),
    })
}

async fn built(project: &ScratchProject) -> BuiltTarget {
    let loaded = Project::load(project.path("mcman.kdl"))
        .await
        .unwrap_or_else(|error| panic!("{}", said(&error)));

    build(
        &project.context().await,
        &loaded,
        &TargetSelection::Named(vec!["pack".to_owned()]),
        &LockfileReuse::Prefer,
        &TaskReporter::silent(),
    )
    .await
    .expect("builds")
    .pop()
    .expect("one target")
}

async fn to_modrinth(
    project: &ScratchProject,
    server: &RecordingServer,
    token: Option<&str>,
) -> miette::Result<PendingRelease> {
    let mut context = project.context().await;
    context.api_urls.modrinth = server.url.clone();
    context.credentials.modrinth_token = token.map(str::to_owned);
    let page = ReleasePage::Modrinth {
        project: "neko".to_owned(),
    };
    let built = built(project).await;

    PendingRelease::prepare(
        &context,
        page,
        built,
        Channel::Beta,
        "what changed".to_owned(),
    )
    .await
}

fn posted(server: &RecordingServer) -> Vec<Received> {
    server
        .requests()
        .into_iter()
        .filter(|received| received.line.starts_with("POST"))
        .collect()
}

fn said(error: &miette::Report) -> String {
    let messages: Vec<String> = error.chain().map(ToString::to_string).collect();

    messages.join(": ")
}

fn holds(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

#[tokio::test]
async fn a_new_version_goes_to_modrinth_with_the_built_pack() {
    let (project, server) = (pack(), empty_modrinth_project((200, r#"{"id":"VVVV"}"#)));

    let pending = to_modrinth(&project, &server, Some(MODRINTH_TOKEN))
        .await
        .expect("prepares");
    let before_sending = server.lines();
    let address = pending
        .publish(&TaskReporter::silent())
        .await
        .expect("publishes");

    assert_eq!(
        before_sending,
        ["GET /v2/project/neko", "GET /v2/project/AAAA/version"]
    );
    assert_eq!(address, "https://modrinth.com/modpack/neko/version/VVVV");
    let [upload] = posted(&server).try_into().expect("one upload");
    assert_eq!(upload.header("authorization"), Some(MODRINTH_TOKEN));
    assert!(upload
        .header("user-agent")
        .is_some_and(|agent| agent.starts_with("mcman/")));
    let text = upload.text();
    for part in [
        r#""project_id":"AAAA""#,
        r#""name":"Neko 1.2.0""#,
        r#""version_number":"1.2.0""#,
        r#""version_type":"beta""#,
        r#""changelog":"what changed""#,
        r#""game_versions":["1.21.1"]"#,
        r#""loaders":["fabric"]"#,
        r#""dependencies":[]"#,
        r#""file_parts":["file"]"#,
        r#""primary_file":"file""#,
        r#"filename="pack-1.2.0.mrpack""#,
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
    assert!(text.find(r#"name="data""#) < text.find(r#"name="file""#));
    let archive = std::fs::read(project.path("out/pack.mrpack")).expect("the mrpack");
    assert!(holds(&upload.body, &archive));
}

#[tokio::test]
async fn a_version_modrinth_already_has_stops_the_publish() {
    let server = RecordingServer::start(|line| match line {
        "GET /v2/project/neko" => modrinth("modpack", &["v1.2.0"]),
        "GET /v2/project/AAAA/version" => modrinth_versions(&["1.2.0"]),
        _ => (404, String::new()),
    });

    let error = to_modrinth(&pack(), &server, Some(MODRINTH_TOKEN))
        .await
        .err()
        .expect("stops");

    assert!(
        said(&error).contains("already has version `1.2.0`"),
        "{error:?}"
    );
    assert!(posted(&server).is_empty());
}

#[tokio::test]
async fn a_refused_upload_says_why_without_repeating_the_token() {
    let answer = r#"{"error":"unauthorized","description":"mrp_not_a_real_token is not valid"}"#;
    let (project, server) = (pack(), empty_modrinth_project((401, answer)));
    let pending = to_modrinth(&project, &server, Some(MODRINTH_TOKEN))
        .await
        .expect("prepares");

    let error = pending
        .publish(&TaskReporter::silent())
        .await
        .expect_err("refused");

    let said = said(&error);
    assert!(
        said.contains("401") && said.contains("unauthorized"),
        "{said}"
    );
    assert!(!said.contains(MODRINTH_TOKEN), "{said}");
    assert_eq!(posted(&server).len(), 1);
}

#[tokio::test]
async fn nothing_is_sent_to_modrinth_without_a_token() {
    let (project, server) = (pack(), empty_modrinth_project((200, r#"{"id":"VVVV"}"#)));
    let pending = to_modrinth(&project, &server, None)
        .await
        .expect("looking needs no token");

    let error = pending
        .publish(&TaskReporter::silent())
        .await
        .expect_err("refused");

    assert!(said(&error).contains("MODRINTH_TOKEN"), "{error:?}");
    assert!(posted(&server).is_empty());
}

#[tokio::test]
async fn a_modrinth_project_that_is_missing_or_not_a_modpack_stops_the_publish() {
    let gone = RecordingServer::start(|_| (404, String::new()));
    let a_mod = RecordingServer::start(|line| match line {
        "GET /v2/project/neko" => modrinth("mod", &["v1.0.0"]),
        _ => (404, String::new()),
    });
    let project = pack();

    let missing = to_modrinth(&project, &gone, None)
        .await
        .err()
        .expect("stops");
    let wrong_kind = to_modrinth(&project, &a_mod, None)
        .await
        .err()
        .expect("stops");

    assert!(said(&missing).contains("has no project"), "{missing:?}");
    assert!(
        said(&wrong_kind).contains("is a mod, not a modpack"),
        "{wrong_kind:?}"
    );
}

fn git(project: &ScratchProject, date: &str, arguments: &[&str]) {
    let status = Command::new("git")
        .current_dir(project.path(""))
        .args(["-c", "user.name=test", "-c", "user.email=test@localhost"])
        .args(["-c", "commit.gpgsign=false", "-c", "tag.gpgsign=false"])
        .args(arguments)
        .env("GIT_COMMITTER_DATE", date)
        .status()
        .expect("git runs");
    assert!(status.success(), "git {arguments:?}");
}

async fn released(project: &ScratchProject, version: &str, date: &str) {
    project.write("mcman.kdl", &MANIFEST.replace("1.2.0", version));
    built(project).await;
    git(project, date, &["add", "mcman.kdl", "mcman.lock"]);
    git(project, date, &["commit", "-qm", version]);
    git(project, date, &["tag", &format!("v{version}")]);
}

#[tokio::test]
async fn the_changelog_starts_at_the_newest_tag_that_had_another_version() {
    let project = pack();
    let manifest = project.path("mcman.kdl");
    let previous = async || {
        previous_release_tag(&manifest, "pack", "1.2.0")
            .await
            .expect("looks")
    };
    assert_eq!(previous().await, None);
    git(&project, "2020-01-01T00:00:00Z", &["init", "-q"]);
    assert_eq!(previous().await, None);

    released(&project, "0.9.0", "2021-01-01T00:00:00Z").await;
    released(&project, "1.0.0", "2022-01-01T00:00:00Z").await;
    assert_eq!(previous().await.as_deref(), Some("v1.0.0"));
    released(&project, "1.2.0", "2023-01-01T00:00:00Z").await;

    assert_eq!(previous().await.as_deref(), Some("v1.0.0"));
}
