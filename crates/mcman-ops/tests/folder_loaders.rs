mod common;

use common::building::{build_all, build_all_with};
use std::{sync::Arc, sync::Mutex, thread};

use mcman_output::TaskReporter;
use mcman_resolve::{
    context::AppContext, project::Project, reuse::LockfileReuse, update::update_lockfile,
};
use mcman_test_support::{fake_server::FakeServer, scratch_project::ScratchProject};
use miette::{Diagnostic, Report};
use tiny_http::{Response, Server};

const JAR: &str = "jar bytes";
const JAR_SHA1: &str = "01c56e3ae46c962debe4976038d5ba38d1e61ef7";
const JAR_SHA512: &str = "29e1467e4d10fbfc5904c8cad0b6095c72f9b0b2742d593b596306172f96ef28071b4290550a6e56e4831316f750a62d93b3764c79ed680177f11d11b5350951";

const HYBRID: &str = r#"
platform minecraft version="1.21.1"
platform paper build="1"
platform fabric loader="0.16.10"
"#;

struct Modrinth {
    url: String,
    asked: Arc<Mutex<Vec<String>>>,
}

fn modrinth() -> Modrinth {
    let server = Server::http("127.0.0.1:0").expect("a free port");
    let url = format!("http://{}", server.server_addr());
    let asked: Arc<Mutex<Vec<String>>> = Arc::default();
    let received = Arc::clone(&asked);
    let base = url.clone();

    thread::spawn(move || {
        for request in server.incoming_requests() {
            let requested = request.url().to_owned();
            let body = match requested.split('?').next() {
                Some("/v2/project/luck/version") => versions(&base, &requested),
                Some("/v2/projects") => PROJECT.to_owned(),
                Some("/fabric.jar" | "/paper.jar") => JAR.to_owned(),
                _ => String::new(),
            };
            received.lock().expect("the request list").push(requested);
            let _ = request.respond(Response::from_string(body));
        }
    });

    Modrinth { url, asked }
}

const PROJECT: &str = r#"[{"id":"LUCK","slug":"luck","title":"Luck","description":"","client_side":"optional","server_side":"required","game_versions":[],"loaders":[],"versions":[]}]"#;

fn versions(base: &str, requested: &str) -> String {
    let filter = requested.split_once("loaders=").map(|(_, filter)| filter);
    let versions: Vec<String> = [("fabric", "2-fabric"), ("paper", "1-paper")]
        .into_iter()
        .filter(|(loader, _)| filter.is_none_or(|filter| filter.contains(loader)))
        .map(|(loader, number)| {
            format!(
                r#"{{"id":"{loader}-id","project_id":"LUCK","name":"{number}","version_number":"{number}","version_type":"release","date_published":"2026-01-01T00:00:00Z","game_versions":["1.21.1"],"loaders":["{loader}"],"dependencies":[],"files":[{{"url":"{base}/{loader}.jar","filename":"luck-{loader}.jar","primary":true,"size":9,"hashes":{{"sha1":"{JAR_SHA1}","sha512":"{JAR_SHA512}"}}}}]}}"#
            )
        })
        .collect();

    format!("[{}]", versions.join(","))
}

async fn context(project: &ScratchProject, server: &str) -> AppContext {
    let mut context = project.context().await;
    context.api_urls.modrinth = server.to_owned();
    context.api_urls.github = server.to_owned();
    context
}

fn codes(report: &Report) -> Vec<String> {
    let mut diagnostic: Option<&dyn Diagnostic> = Some(report.as_ref());
    let mut codes = Vec::new();

    while let Some(current) = diagnostic {
        codes.extend(current.code().map(|code| code.to_string()));
        diagnostic = current.diagnostic_source();
    }

    codes
}

#[tokio::test]
async fn each_folder_takes_the_builds_it_can_load() {
    let server = modrinth();
    let project = ScratchProject::new(&format!(
        r#"{HYBRID}
dir plugins {{
    use modrinth luck
}}
dir mods {{
    use modrinth luck
}}
target "out" path="./out"
"#
    ));
    let context = context(&project, &server.url).await;

    build_all_with(&project, &context, LockfileReuse::Prefer)
        .await
        .expect("the build");

    assert_eq!(project.read("out/plugins/luck-paper.jar"), JAR);
    assert_eq!(project.read("out/mods/luck-fabric.jar"), JAR);
    assert!(!project.path("out/plugins/luck-fabric.jar").exists());

    let locked = project.read("mcman.lock");
    let asked_before = server.asked.lock().expect("the request list").len();
    build_all_with(&project, &context, LockfileReuse::Only)
        .await
        .expect("the lockfile still fits");
    let asked_after = server.asked.lock().expect("the request list").len();
    assert_eq!(asked_before, asked_after);

    let loaded = Project::load(project.path("mcman.kdl"))
        .await
        .expect("the manifest loads");
    update_lockfile(
        &context,
        &loaded,
        &LockfileReuse::Never,
        &TaskReporter::open(),
    )
    .await
    .expect("the update");
    assert_eq!(project.read("mcman.lock"), locked);
}

#[tokio::test]
async fn outside_the_folders_a_project_with_both_builds_is_not_guessed() {
    let server = modrinth();
    let project = ScratchProject::new(&format!(
        "{HYBRID}\nuse modrinth luck\ntarget \"out\" path=\"./out\"\n"
    ));
    let context = context(&project, &server.url).await;

    let report = build_all_with(&project, &context, LockfileReuse::Prefer)
        .await
        .expect_err("both builds are in reach");

    assert_eq!(codes(&report), ["mcman::resolve", "mcman::mod_or_plugin"]);
}

#[tokio::test]
async fn loader_on_the_entry_wins_over_its_folder() {
    let server = modrinth();
    let project = ScratchProject::new(&format!(
        r#"{HYBRID}
dir plugins {{
    use modrinth luck loader="fabric"
}}
target "out" path="./out"
"#
    ));
    let context = context(&project, &server.url).await;

    build_all_with(&project, &context, LockfileReuse::Prefer)
        .await
        .expect("the build");

    assert_eq!(project.read("out/plugins/luck-fabric.jar"), JAR);
}

const RELEASE: &str = r#"{
    "tag_name": "1.0",
    "name": "1.0",
    "assets": [
        { "name": "luck-fabric-1.0.jar", "size": 9, "browser_download_url": "{server}/jar" },
        { "name": "luck-paper-1.0.jar", "size": 9, "browser_download_url": "{server}/jar" }
    ]
}"#;

#[tokio::test]
async fn a_release_gives_each_folder_the_asset_named_for_it() {
    let server = FakeServer::start([("/repos/a/luck/releases/latest", RELEASE), ("/jar", JAR)]);
    let project = ScratchProject::new(&format!(
        r#"{HYBRID}
dir plugins {{
    use github "a/luck"
}}
dir mods {{
    use github "a/luck" asset="luck-*.jar"
}}
target "out" path="./out"
"#
    ));
    let context = context(&project, &server.url).await;

    build_all_with(&project, &context, LockfileReuse::Prefer)
        .await
        .expect("the build");

    assert_eq!(project.read("out/plugins/luck-paper-1.0.jar"), JAR);
    assert_eq!(project.read("out/mods/luck-fabric-1.0.jar"), JAR);
}

#[tokio::test]
async fn hangar_is_refused_in_the_mods_folder() {
    let project = ScratchProject::new(&format!(
        r#"{HYBRID}
dir mods {{
    use hangar "ViaVersion"
}}
target "out" path="./out"
"#
    ));

    let report = build_all(&project, LockfileReuse::Prefer)
        .await
        .expect_err("hangar has no mods");

    assert_eq!(
        codes(&report),
        ["mcman::resolve", "mcman::no_build_for_folder"]
    );
}
