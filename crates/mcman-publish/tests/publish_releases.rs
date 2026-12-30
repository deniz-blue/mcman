mod common;

use std::process::Command;

use common::recording_server::{Received, RecordingServer};
use mcman_model::addons::channel::Channel;
use mcman_ops::project::targets::{self, BuiltTarget};
use mcman_output::TaskReporter;
use mcman_publish::{
    changelog::{previous_release, PreviousRelease},
    destination::ReleasePage,
    release::PendingRelease,
};
use mcman_resolve::{project::Project, reuse::LockfileReuse, selection::TargetSelection};
use mcman_test_support::scratch_project::ScratchProject;

const MANIFEST: &str = r#"
platform minecraft version="1.21.1"
platform fabric loader="0.16.0"
meta name="Neko" version="1.2.0"
use file "./options.txt"
target pack path="./out" type=mrpack
target cf path="./cf" type=curseforge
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

async fn built(project: &ScratchProject, target: &str) -> BuiltTarget {
    let loaded = Project::load(project.path("mcman.kdl"))
        .await
        .unwrap_or_else(|error| panic!("{}", said(&error)));

    targets::build(
        &project.context().await,
        &loaded,
        &TargetSelection::Named(vec![target.to_owned()]),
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
    let built = built(project, "pack").await;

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

const CURSEFORGE_KEY: &str = "not-a-real-api-key";
const CURSEFORGE_TOKEN: &str = "not-a-real-upload-token";

fn curseforge(class: u32, files: &'static str, uploaded: (u16, &'static str)) -> RecordingServer {
    RecordingServer::start(move |line| {
        let answer = match line {
            "GET /v1/mods/123456" => format!(
                r#"{{"data":{{"id":123456,"slug":"neko","name":"Neko","classId":{class}}}}}"#
            ),
            "GET /v1/mods/123456/files" => format!(r#"{{"data":[{files}]}}"#),
            "GET /api/game/version-types" => {
                r#"[{"id":1,"name":"Bukkit","slug":"bukkit"},{"id":75125,"name":"Minecraft 1.21","slug":"minecraft-1-21"}]"#.to_owned()
            }
            "GET /api/game/versions" => {
                r#"[{"id":7,"gameVersionTypeID":1,"name":"1.21.1","slug":"1-21-1"},{"id":11779,"gameVersionTypeID":75125,"name":"1.21.1","slug":"1-21-1"},{"id":8,"gameVersionTypeID":75125,"name":"1.21","slug":"1-21"}]"#.to_owned()
            }
            "POST /api/projects/123456/upload-file" => {
                return (uploaded.0, uploaded.1.to_owned())
            }
            _ => return (404, String::new()),
        };

        (200, answer)
    })
}

async fn to_curseforge(
    project: &ScratchProject,
    server: &RecordingServer,
    key: Option<&str>,
    token: Option<&str>,
) -> miette::Result<PendingRelease> {
    let mut context = project.context().await;
    context.api_urls.curseforge = format!("{}/v1", server.url);
    context.api_urls.curseforge_upload = server.url.clone();
    context.credentials.curseforge_api_key = key.map(str::to_owned);
    context.credentials.curseforge_upload_token = token.map(str::to_owned);
    let page = ReleasePage::CurseForge { project: 123_456 };
    let built = built(project, "cf").await;

    PendingRelease::prepare(
        &context,
        page,
        built,
        Channel::Alpha,
        "what changed".to_owned(),
    )
    .await
}

#[tokio::test]
async fn a_new_file_goes_to_curseforge_under_the_minecraft_version() {
    let (project, server) = (pack(), curseforge(4471, "", (200, r#"{"id":999}"#)));

    let pending = to_curseforge(
        &project,
        &server,
        Some(CURSEFORGE_KEY),
        Some(CURSEFORGE_TOKEN),
    )
    .await
    .expect("prepares");
    let address = pending
        .publish(&TaskReporter::silent())
        .await
        .expect("publishes");

    assert_eq!(
        address,
        "https://www.curseforge.com/minecraft/modpacks/neko/files/999"
    );
    for request in server.requests() {
        if request.line.contains("/api/") {
            assert_eq!(request.header("x-api-token"), Some(CURSEFORGE_TOKEN));
            assert_eq!(request.header("x-api-key"), None);
        } else {
            assert_eq!(request.header("x-api-key"), Some(CURSEFORGE_KEY));
            assert_eq!(request.header("x-api-token"), None);
        }
    }
    let [upload] = posted(&server).try_into().expect("one upload");
    let text = upload.text();
    for part in [
        r#""displayName":"Neko 1.2.0""#,
        r#""changelog":"what changed""#,
        r#""changelogType":"markdown""#,
        r#""releaseType":"alpha""#,
        r#""gameVersions":[11779]"#,
        r#"filename="cf-1.2.0.zip""#,
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
    let archive = std::fs::read(project.path("cf/cf.zip")).expect("the pack");
    assert!(holds(&upload.body, &archive));
}

#[tokio::test]
async fn a_file_curseforge_already_has_stops_the_publish() {
    let files = r#"{"id":5,"modId":123456,"fileName":"cf-1.2.0.zip","displayName":"Neko 1.2.0","fileLength":1}"#;
    let server = curseforge(4471, files, (200, r#"{"id":999}"#));

    let error = to_curseforge(
        &pack(),
        &server,
        Some(CURSEFORGE_KEY),
        Some(CURSEFORGE_TOKEN),
    )
    .await
    .err()
    .expect("stops");

    assert!(
        said(&error).contains("already has `Neko 1.2.0`"),
        "{error:?}"
    );
    assert!(posted(&server).is_empty());
}

#[tokio::test]
async fn curseforge_needs_the_key_to_look_and_the_token_to_upload() {
    let (project, server) = (pack(), curseforge(4471, "", (200, r#"{"id":999}"#)));

    let no_key = to_curseforge(&project, &server, None, Some(CURSEFORGE_TOKEN))
        .await
        .err()
        .expect("stops");
    let pending = to_curseforge(&project, &server, Some(CURSEFORGE_KEY), None)
        .await
        .expect("looking needs no upload token");
    let no_token = pending
        .publish(&TaskReporter::silent())
        .await
        .expect_err("refused");

    assert!(said(&no_key).contains("CURSEFORGE_API_KEY"), "{no_key:?}");
    assert!(
        said(&no_token).contains("CURSEFORGE_UPLOAD_TOKEN"),
        "{no_token:?}"
    );
    assert!(posted(&server).is_empty());
}

#[tokio::test]
async fn curseforge_refusals_and_wrong_projects_are_reported() {
    let answer = r#"{"errorCode":1001,"errorMessage":"bad token not-a-real-upload-token"}"#;
    let (project, server) = (pack(), curseforge(4471, "", (403, answer)));
    let a_mod = curseforge(6, "", (200, r#"{"id":999}"#));
    let pending = to_curseforge(
        &project,
        &server,
        Some(CURSEFORGE_KEY),
        Some(CURSEFORGE_TOKEN),
    )
    .await
    .expect("prepares");

    let refused = pending
        .publish(&TaskReporter::silent())
        .await
        .expect_err("refused");
    let wrong_kind = to_curseforge(&project, &a_mod, Some(CURSEFORGE_KEY), None)
        .await
        .err()
        .expect("stops");

    let refused = said(&refused);
    assert!(
        refused.contains("403") && refused.contains("1001"),
        "{refused}"
    );
    assert!(!refused.contains(CURSEFORGE_TOKEN), "{refused}");
    assert!(
        said(&wrong_kind).contains("not a modpack"),
        "{wrong_kind:?}"
    );
}

const GITHUB_TOKEN: &str = "not-a-real-github-token";

fn release_json(draft: bool, assets: &str) -> String {
    format!(
        r#"{{"id":1,"tag_name":"1.2.0","upload_url":"{{server}}/uploads/1/assets{{?name,label}}","draft":{draft},"assets":[{assets}],"published_at":null,"body":"notes","html_url":"https://github.com/me/pack/releases/tag/1.2.0"}}"#
    )
}

fn asset_json(name: &str, state: &str) -> String {
    format!(
        r#"{{"id":9,"name":"{name}","state":"{state}","size":1,"browser_download_url":"x","digest":null}}"#
    )
}

fn github(
    published: Option<String>,
    listed: String,
    upload: (u16, &'static str),
) -> RecordingServer {
    RecordingServer::start(move |line| match line {
        "GET /repos/me/pack/releases/tags/1.2.0" => match &published {
            Some(release) => (200, release.clone()),
            None => (404, String::new()),
        },
        "GET /repos/me/pack/releases" => (200, format!("[{listed}]")),
        "POST /repos/me/pack/releases" => (201, release_json(true, "")),
        "POST /uploads/1/assets" => (upload.0, upload.1.to_owned()),
        "PATCH /repos/me/pack/releases/1" => (200, release_json(false, "")),
        "DELETE /repos/me/pack/releases/assets/9" => (204, String::new()),
        _ => (404, String::new()),
    })
}

async fn to_github(
    project: &ScratchProject,
    server: &RecordingServer,
    token: Option<&str>,
) -> miette::Result<PendingRelease> {
    let mut context = project.context().await;
    context.api_urls.github = server.url.clone();
    context.credentials.github_token = token.map(str::to_owned);
    let page = ReleasePage::GitHub {
        repository: "me/pack".parse().expect("a repository"),
    };
    let built = built(project, "pack").await;

    PendingRelease::prepare(
        &context,
        page,
        built,
        Channel::Beta,
        "what changed".to_owned(),
    )
    .await
}

async fn sent_to_github(project: &ScratchProject, server: &RecordingServer) -> String {
    to_github(project, server, Some(GITHUB_TOKEN))
        .await
        .expect("prepares")
        .publish(&TaskReporter::silent())
        .await
        .expect("publishes")
}

fn changes(server: &RecordingServer) -> Vec<String> {
    server
        .lines()
        .into_iter()
        .filter(|line| !line.starts_with("GET"))
        .collect()
}

#[tokio::test]
async fn a_new_github_release_is_a_draft_until_the_pack_is_in_it() {
    let (project, server) = (pack(), github(None, String::new(), (201, "{}")));

    let address = sent_to_github(&project, &server).await;

    assert_eq!(address, "https://github.com/me/pack/releases/tag/1.2.0");
    assert_eq!(
        changes(&server),
        [
            "POST /repos/me/pack/releases",
            "POST /uploads/1/assets",
            "PATCH /repos/me/pack/releases/1"
        ]
    );
    let requests = server.requests();
    assert!(requests
        .iter()
        .all(|request| request.header("authorization") == Some("Bearer not-a-real-github-token")));
    let [create, upload, publish] = requests
        .into_iter()
        .filter(|request| !request.line.starts_with("GET"))
        .collect::<Vec<_>>()
        .try_into()
        .expect("three changes");
    for part in [
        r#""tag_name":"1.2.0""#,
        r#""name":"Neko 1.2.0""#,
        r#""body":"what changed""#,
        r#""prerelease":true"#,
        r#""draft":true"#,
    ] {
        assert!(create.text().contains(part), "{part} in {}", create.text());
    }
    assert_eq!(upload.url, "/uploads/1/assets?name=pack-1.2.0.mrpack");
    let archive = std::fs::read(project.path("out/pack.mrpack")).expect("the mrpack");
    assert!(upload.body == archive);
    assert_eq!(publish.text(), r#"{"draft":false}"#);
}

#[tokio::test]
async fn a_release_that_is_there_gets_the_file_and_keeps_its_notes() {
    let there = release_json(false, &asset_json("cf-1.2.0.zip", "uploaded"));
    let (project, server) = (pack(), github(Some(there), String::new(), (201, "{}")));

    let pending = to_github(&project, &server, Some(GITHUB_TOKEN))
        .await
        .expect("prepares");
    let keeps_notes = !pending.writes_changelog();
    pending
        .publish(&TaskReporter::silent())
        .await
        .expect("publishes");

    assert!(keeps_notes);
    assert_eq!(changes(&server), ["POST /uploads/1/assets"]);
}

#[tokio::test]
async fn a_draft_left_by_a_failed_upload_is_finished() {
    let draft = release_json(true, &asset_json("pack-1.2.0.mrpack", "starter"));
    let (project, server) = (pack(), github(None, draft, (201, "{}")));

    sent_to_github(&project, &server).await;

    assert_eq!(
        changes(&server),
        [
            "DELETE /repos/me/pack/releases/assets/9",
            "POST /uploads/1/assets",
            "PATCH /repos/me/pack/releases/1"
        ]
    );
}

#[tokio::test]
async fn a_pack_already_in_the_release_stops_the_publish() {
    let there = release_json(false, &asset_json("pack-1.2.0.mrpack", "uploaded"));
    let server = github(Some(there), String::new(), (201, "{}"));

    let error = to_github(&pack(), &server, Some(GITHUB_TOKEN))
        .await
        .err()
        .expect("stops");

    assert!(
        said(&error).contains("already has `pack-1.2.0.mrpack`"),
        "{error:?}"
    );
    assert!(changes(&server).is_empty());
}

#[tokio::test]
async fn github_needs_a_token_and_a_repository_and_refusals_keep_the_token_out() {
    let answer = r#"{"message":"not-a-real-github-token may not do that"}"#;
    let (project, server) = (pack(), github(None, String::new(), (403, answer)));
    let gone = RecordingServer::start(|_| (404, String::new()));

    let no_token = to_github(&project, &server, None)
        .await
        .expect("looking needs no token")
        .publish(&TaskReporter::silent())
        .await
        .expect_err("refused");
    let changed_without_a_token = changes(&server);
    let refused = to_github(&project, &server, Some(GITHUB_TOKEN))
        .await
        .expect("prepares")
        .publish(&TaskReporter::silent())
        .await
        .expect_err("refused");
    let missing = to_github(&project, &gone, None).await.err().expect("stops");

    assert!(said(&no_token).contains("GITHUB_TOKEN"), "{no_token:?}");
    assert!(changed_without_a_token.is_empty());
    let refused = said(&refused);
    assert!(refused.contains("403"), "{refused}");
    assert!(!refused.contains(GITHUB_TOKEN), "{refused}");
    assert!(said(&missing).contains("no repository"), "{missing:?}");
    assert!(!changes(&server)
        .iter()
        .any(|line| line.starts_with("PATCH")));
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

async fn previous(project: &ScratchProject) -> Result<String, String> {
    let manifest = project.path("mcman.kdl");

    match previous_release(&manifest, "pack", "1.2.0")
        .await
        .expect("does not stop the publish")
    {
        PreviousRelease::Tagged { tag, .. } => Ok(tag),
        PreviousRelease::NotFound { reason } => Err(reason),
    }
}

async fn released(project: &ScratchProject, version: &str, date: &str) {
    project.write("mcman.kdl", &MANIFEST.replace("1.2.0", version));
    built(project, "pack").await;
    git(project, date, &["add", "mcman.kdl", "mcman.lock"]);
    git(project, date, &["commit", "-qm", version]);
    git(project, date, &["tag", &format!("v{version}")]);
}

#[tokio::test]
async fn the_changelog_starts_at_the_newest_tag_that_had_another_version() {
    let project = pack();
    let none = Err("there is no earlier git tag".to_owned());
    assert_eq!(previous(&project).await, none);
    git(&project, "2020-01-01T00:00:00Z", &["init", "-q"]);
    assert_eq!(previous(&project).await, none);

    released(&project, "0.9.0", "2021-01-01T00:00:00Z").await;
    released(&project, "1.0.0", "2022-01-01T00:00:00Z").await;
    assert_eq!(previous(&project).await, Ok("v1.0.0".to_owned()));
    released(&project, "1.2.0", "2023-01-01T00:00:00Z").await;

    assert_eq!(previous(&project).await, Ok("v1.0.0".to_owned()));
}

fn tagged(project: &ScratchProject, tag: &str, date: &str, file: &str) {
    git(project, date, &["add", file]);
    git(project, date, &["commit", "-qm", tag]);
    git(project, date, &["tag", tag]);
}

#[tokio::test]
async fn a_tag_with_a_lockfile_that_cannot_be_read_means_no_changelog() {
    let project = pack();
    git(&project, "2020-01-01T00:00:00Z", &["init", "-q"]);
    released(&project, "1.0.0", "2021-01-01T00:00:00Z").await;
    project.write("mcman.lock", "from an older mcman {");
    tagged(&project, "v1.1.0", "2022-01-01T00:00:00Z", "mcman.lock");

    let why = previous(&project).await.expect_err("no changelog");

    assert!(why.contains("`v1.1.0` cannot be read"), "{why}");
}

#[tokio::test]
async fn a_tag_from_before_the_target_means_no_changelog() {
    let project = pack();
    git(&project, "2020-01-01T00:00:00Z", &["init", "-q"]);
    tagged(
        &project,
        "before-mcman",
        "2021-01-01T00:00:00Z",
        "options.txt",
    );
    assert_eq!(
        previous(&project).await,
        Err("`before-mcman` has no `pack` target".to_owned())
    );

    project.write(
        "mcman.kdl",
        &MANIFEST.replace("target pack ", "target older "),
    );
    built(&project, "older").await;
    tagged(
        &project,
        "before-the-target",
        "2022-01-01T00:00:00Z",
        "mcman.lock",
    );

    assert_eq!(
        previous(&project).await,
        Err("`before-the-target` has no `pack` target".to_owned())
    );
}
