mod common;

use common::building::{build_all, build_all_with};
use std::io::{Cursor, Write};

use common::diagnostics::{error_code, help_of};
use mcman_io::checksum::{ChecksumAlgorithm, ChecksumHasher};
use mcman_output::TaskReporter;
use mcman_resolve::{project::Project, reuse::LockfileReuse, update::update_lockfile};
use mcman_test_support::{fake_server::FakeServer, scratch_project::ScratchProject};
use miette::Report;
use zip::{write::FileOptions, ZipWriter};

const JAR: &str = "jar bytes";
const ZIPPED_JAR: &str = "PK jar bytes";

async fn build(manifest: &str, server: &FakeServer) -> (ScratchProject, miette::Result<()>) {
    let project = ScratchProject::new(manifest);
    let mut context = project.context().await;
    context.api_urls.papermc = server.url.clone();
    context.api_urls.fabric_meta = server.url.clone();
    context.api_urls.mojang_meta = server.url.clone();
    context.api_urls.forge_files = server.url.clone();
    context.api_urls.forge_maven = server.url.clone();
    context.api_urls.neoforge_maven = server.url.clone();
    context.api_urls.hangar = server.url.clone();
    context.api_urls.spiget = server.url.clone();
    context.api_urls.github = server.url.clone();
    context.api_urls.curseforge = server.url.clone();
    context.credentials.curseforge_api_key = Some("test-key".to_owned());

    let built = build_all_with(&project, &context, LockfileReuse::Prefer).await;
    (project, built)
}

async fn built(manifest: &str, server: &FakeServer) -> ScratchProject {
    let (project, built) = build(manifest, server).await;
    built.expect("the build");
    project
}

async fn report_of(manifest: &str, server: &FakeServer) -> Report {
    let (_, built) = build(manifest, server).await;
    built.expect_err("the build is refused")
}

async fn refused(manifest: &str, server: &FakeServer) -> String {
    error_code(&report_of(manifest, server).await)
}

fn paper_service() -> FakeServer {
    FakeServer::start([
        (
            "/projects/paper/versions/1.21.1/builds",
            include_str!("fixtures/papermc-paper-builds.json"),
        ),
        (
            "/projects/paper/versions/26.4.1/builds",
            include_str!("fixtures/papermc-paper-alpha-builds.json"),
        ),
        (
            "/projects/paper/versions/26.4.1/builds/82",
            include_str!("fixtures/papermc-paper-alpha-build.json"),
        ),
        (
            "/projects/velocity/versions",
            include_str!("fixtures/papermc-velocity-versions.json"),
        ),
        (
            "/projects/velocity/versions/4.4.2-SNAPSHOT/builds",
            include_str!("fixtures/papermc-velocity-beta-builds.json"),
        ),
        (
            "/projects/velocity/versions/4.4.1/builds",
            include_str!("fixtures/papermc-velocity-stable-builds.json"),
        ),
        ("/jar", JAR),
    ])
}

#[tokio::test]
async fn paper_takes_the_latest_release_build_for_the_minecraft_version() {
    let server = paper_service();

    let project = built(
        r#"
platform minecraft version="1.21.1"
use papermc paper
target "out" path="./out"
"#,
        &server,
    )
    .await;

    assert_eq!(project.read("out/paper-1.21.1-133.jar"), JAR);
    let lockfile = project.read("mcman.lock");
    assert!(
        lockfile.contains(r#"use papermc paper version="1.21.1" build="133""#),
        "{lockfile}"
    );
}

#[tokio::test]
async fn paper_takes_an_alpha_build_only_when_it_is_named() {
    let server = paper_service();

    let code = refused(
        r#"
platform minecraft version="26.4.1"
use papermc paper
target "out" path="./out"
"#,
        &server,
    )
    .await;
    assert_eq!(code, "mcman::no_build_in_channel");

    let project = built(
        r#"
platform minecraft version="26.4.1"
use papermc paper build="82"
target "out" path="./out"
"#,
        &server,
    )
    .await;
    assert_eq!(project.read("out/paper-26.4.1-82.jar"), JAR);
}

#[tokio::test]
async fn paper_takes_the_latest_build_its_channel_allows() {
    let server = paper_service();

    let project = built(
        r#"
platform minecraft version="26.4.1"
use papermc paper channel="alpha"
target "out" path="./out"
"#,
        &server,
    )
    .await;

    assert_eq!(project.read("out/paper-26.4.1-83.jar"), JAR);
    let lockfile = project.read("mcman.lock");
    assert!(
        lockfile.contains(r#"use papermc paper version="26.4.1" build="83""#),
        "{lockfile}"
    );

    let code = refused(
        r#"
platform minecraft version="26.4.1"
use papermc paper channel="beta"
target "out" path="./out"
"#,
        &server,
    )
    .await;
    assert_eq!(code, "mcman::no_build_in_channel");
}

#[tokio::test]
async fn velocity_takes_a_beta_version_on_the_beta_channel() {
    let server = paper_service();

    let project = built(
        r#"
use papermc velocity channel="beta"
target "out" path="./out"
"#,
        &server,
    )
    .await;

    assert_eq!(project.read("out/velocity-4.4.2-SNAPSHOT-2.jar"), JAR);
}

#[tokio::test]
async fn a_channel_and_a_build_are_refused_together() {
    let server = paper_service();

    for manifest in [
        r#"
platform minecraft version="26.4.1"
use papermc paper build="82" channel="alpha"
target "out" path="./out"
"#,
        r#"
platform minecraft version="26.4.1"
platform paper build="82"
use papermc paper channel="alpha"
target "out" path="./out"
"#,
    ] {
        assert_eq!(
            refused(manifest, &server).await,
            "mcman::channel_with_build"
        );
    }
}

#[tokio::test]
async fn velocity_takes_its_latest_version_that_has_a_release_build() {
    let server = paper_service();

    let project = built(
        r#"
use papermc velocity
target "out" path="./out"
"#,
        &server,
    )
    .await;

    let lockfile = project.read("mcman.lock");
    assert!(
        lockfile.contains(r#"use papermc velocity version="4.4.1""#),
        "{lockfile}"
    );
}

fn fabric_service() -> FakeServer {
    FakeServer::start([
        (
            "/v2/versions/loader",
            include_str!("fixtures/fabric-loader.json"),
        ),
        (
            "/v2/versions/installer",
            include_str!("fixtures/fabric-installer.json"),
        ),
        ("/v2/versions/loader/1.21.1/0.16.10/2.0.1/server/jar", JAR),
        ("/v2/versions/loader/1.21.1/0.20.1/2.0.1/server/jar", JAR),
    ])
}

#[tokio::test]
async fn fabric_takes_the_loader_of_the_platform() {
    let server = fabric_service();

    let project = built(
        r#"
platform minecraft version="1.21.1"
platform fabric loader="0.16.10"
use fabric server
target "out" path="./out"
"#,
        &server,
    )
    .await;

    assert_eq!(
        project.read("out/fabric-server-mc.1.21.1-loader.0.16.10-launcher.2.0.1.jar"),
        JAR
    );
    let lockfile = project.read("mcman.lock");
    assert!(
        lockfile.contains(r#"use fabric server loader="0.16.10" installer="2.0.1""#),
        "{lockfile}"
    );
}

#[tokio::test]
async fn fabric_without_a_loader_takes_the_latest_stable_one() {
    let server = fabric_service();

    let project = built(
        r#"
platform minecraft version="1.21.1"
use fabric server
target "out" path="./out"
"#,
        &server,
    )
    .await;

    assert_eq!(
        project.read("out/fabric-server-mc.1.21.1-loader.0.20.1-launcher.2.0.1.jar"),
        JAR
    );
}

fn hangar_service() -> FakeServer {
    FakeServer::start([
        (
            "/projects/ViaVersion/versions",
            include_str!("fixtures/hangar-versions.json"),
        ),
        (
            "/projects/ViaVersion/versions/5.13.2",
            include_str!("fixtures/hangar-version.json"),
        ),
        ("/jar", JAR),
    ])
}

#[tokio::test]
async fn hangar_asks_for_the_latest_release_that_fits_the_platform() {
    let server = hangar_service();

    let project = built(
        r#"
platform minecraft version="1.21.1"
platform paper
use hangar ViaVersion
target "out" path="./out"
"#,
        &server,
    )
    .await;

    assert_eq!(project.read("out/ViaVersion-5.13.2.jar"), JAR);
    assert_eq!(
        server.requests()[0],
        "/projects/ViaVersion/versions?channel=Release&platform=PAPER&limit=1&platformVersion=1.21.1"
    );
    let lockfile = project.read("mcman.lock");
    assert!(
        lockfile.contains(r#"use hangar ViaVersion version="5.13.2""#),
        "{lockfile}"
    );
}

#[tokio::test]
async fn hangar_fetches_a_named_version() {
    let server = hangar_service();

    let project = built(
        r#"
platform velocity
use hangar ViaVersion version="5.13.2"
target "out" path="./out"
"#,
        &server,
    )
    .await;

    assert_eq!(project.read("out/ViaVersion-5.13.2.jar"), JAR);
}

fn spiget_service() -> FakeServer {
    FakeServer::start([
        (
            "/resources/6245",
            include_str!("fixtures/spiget-resource.json"),
        ),
        (
            "/resources/6245/versions/latest",
            include_str!("fixtures/spiget-newest-version.json"),
        ),
        (
            "/resources/6245/versions/644618",
            include_str!("fixtures/spiget-newest-version.json"),
        ),
        (
            "/resources/6245/versions/625258",
            include_str!("fixtures/spiget-older-version.json"),
        ),
        ("/resources/6245/download", ZIPPED_JAR),
        (
            "/resources/6245/versions/625258/download/proxy",
            "error code: 1015",
        ),
        (
            "/resources/9089",
            include_str!("fixtures/spiget-external-resource.json"),
        ),
        (
            "/resources/12056",
            include_str!("fixtures/spiget-premium-resource.json"),
        ),
    ])
}

#[tokio::test]
async fn spigot_takes_the_newest_version_into_plugins() {
    let server = spiget_service();

    let project = built(
        r#"
platform minecraft version="1.21.1"
platform paper
dir "plugins" {
    use spigot placeholderapi.6245
}
target "out" path="./out"
"#,
        &server,
    )
    .await;

    assert_eq!(
        project.read("out/plugins/placeholderapi-2.12.3.jar"),
        ZIPPED_JAR
    );
    let lockfile = project.read("mcman.lock");
    assert!(lockfile.contains(r#"version="644618""#), "{lockfile}");
    assert!(
        lockfile.contains("/resources/6245/download?version=644618"),
        "{lockfile}"
    );
}

#[tokio::test]
async fn spigot_never_swaps_a_version_it_cannot_fetch_for_the_newest_one() {
    let server = spiget_service();

    let report = report_of(
        r#"
platform minecraft version="1.21.1"
platform paper
use spigot 6245 version="625258"
target "out" path="./out"
"#,
        &server,
    )
    .await;

    assert_eq!(error_code(&report), "mcman::spigot_version_unavailable");
    let message = format!("{report:?}");
    assert!(
        message.contains("2.12.2") && message.contains("2.12.3"),
        "{message}"
    );
}

#[tokio::test]
async fn spigot_names_both_versions_when_a_locked_file_is_gone() {
    let server = spiget_service();
    let manifest = r#"
platform minecraft version="1.21.1"
platform paper
use spigot 6245
target "out" path="./out"
"#;
    let project = built(manifest, &server).await;
    std::fs::remove_dir_all(project.path("store")).expect("the store is removed");
    server.stop_serving("/resources/6245/download");
    let mut context = project.context().await;
    context.api_urls.spiget = server.url.clone();

    let report = build_all_with(&project, &context, LockfileReuse::Prefer)
        .await
        .expect_err("the build is refused");

    assert_eq!(error_code(&report), "mcman::spigot_version_unavailable");
}

#[tokio::test]
async fn spigot_refuses_what_it_does_not_host() {
    let server = spiget_service();

    let report = report_of(
        "platform minecraft version=\"1.21.1\"\nplatform paper\nuse spigot 9089\ntarget \"out\" path=\"./out\"\n",
        &server,
    )
    .await;

    assert_eq!(error_code(&report), "mcman::spigot_external");
    let message = format!("{report:?}");
    assert!(message.contains("essentialsx.net"), "{message}");
}

#[tokio::test]
async fn spigot_refuses_paid_resources() {
    let server = spiget_service();

    let code = refused(
        "platform minecraft version=\"1.21.1\"\nplatform paper\nuse spigot 12056\ntarget \"out\" path=\"./out\"\n",
        &server,
    )
    .await;

    assert_eq!(code, "mcman::spigot_paid");
}

fn github_service() -> FakeServer {
    FakeServer::start([
        (
            "/repos/EssentialsX/Essentials/releases/latest",
            include_str!("fixtures/github-release.json"),
        ),
        (
            "/repos/EssentialsX/Essentials/releases/tags/2.22.1",
            include_str!("fixtures/github-release.json"),
        ),
        ("/jar", JAR),
    ])
}

#[tokio::test]
async fn github_picks_the_asset_that_matches() {
    let server = github_service();

    let project = built(
        r#"
use github "EssentialsX/Essentials" asset="EssentialsX-*.jar"
target "out" path="./out"
"#,
        &server,
    )
    .await;

    assert_eq!(project.read("out/EssentialsX-2.22.1.jar"), JAR);
    let lockfile = project.read("mcman.lock");
    assert!(lockfile.contains("EssentialsX-2.22.1.jar"), "{lockfile}");
}

#[tokio::test]
async fn github_refuses_to_guess_between_assets() {
    let server = github_service();

    let code = refused(
        r#"
use github "EssentialsX/Essentials" tag="2.22.1"
target "out" path="./out"
"#,
        &server,
    )
    .await;

    assert_eq!(code, "mcman::ambiguous_file");
}

const JAR_SHA1: &str = "01c56e3ae46c962debe4976038d5ba38d1e61ef7";

#[tokio::test]
async fn maven_takes_the_latest_release_of_the_repository() {
    let server = FakeServer::start([
        (
            "/org/xerial/sqlite-jdbc/maven-metadata.xml",
            include_str!("fixtures/maven-metadata.xml"),
        ),
        (
            "/org/xerial/sqlite-jdbc/3.55.0.0/sqlite-jdbc-3.55.0.0.jar.sha1",
            JAR_SHA1,
        ),
        (
            "/org/xerial/sqlite-jdbc/3.55.0.0/sqlite-jdbc-3.55.0.0.jar",
            JAR,
        ),
    ]);

    let project = built(
        &format!(
            r#"
use maven org.xerial sqlite-jdbc repository="{}"
target "out" path="./out"
"#,
            server.url
        ),
        &server,
    )
    .await;

    assert_eq!(project.read("out/sqlite-jdbc-3.55.0.0.jar"), JAR);
}

#[tokio::test]
async fn maven_fetches_the_latest_upload_of_a_snapshot() {
    let server = FakeServer::start([
        (
            "/io/papermc/paper/paper-api/1.21.1-R0.1-SNAPSHOT/maven-metadata.xml",
            include_str!("fixtures/maven-snapshot-metadata.xml"),
        ),
        (
            "/io/papermc/paper/paper-api/1.21.1-R0.1-SNAPSHOT/paper-api-1.21.1-R0.1-20250328.161643-128.jar",
            JAR,
        ),
    ]);

    let project = built(
        &format!(
            r#"
use maven io.papermc.paper paper-api repository="{}" version="1.21.1-R0.1-SNAPSHOT"
target "out" path="./out"
"#,
            server.url
        ),
        &server,
    )
    .await;

    assert_eq!(project.read("out/paper-api-1.21.1-R0.1-SNAPSHOT.jar"), JAR);
}

fn curseforge_service() -> FakeServer {
    FakeServer::start([
        (
            "/mods/search",
            include_str!("fixtures/curseforge-search.json"),
        ),
        (
            "/mods/238222/files",
            include_str!("fixtures/curseforge-files.json"),
        ),
        ("/jar", JAR),
    ])
}

#[tokio::test]
async fn curseforge_takes_the_latest_release_for_the_loader() {
    let server = curseforge_service();

    let project = built(
        r#"
platform minecraft version="1.21.1"
platform neoforge loader="21.1.200"
use curseforge jei
target "out" path="./out"
"#,
        &server,
    )
    .await;

    assert_eq!(project.read("out/jei-neoforge-1.jar"), JAR);
    let lockfile = project.read("mcman.lock");
    assert!(
        lockfile.contains(r#"use curseforge jei version="1001""#),
        "{lockfile}"
    );
}

#[tokio::test]
async fn curseforge_allows_a_beta_when_asked() {
    let server = curseforge_service();

    let project = built(
        r#"
platform minecraft version="1.21.1"
platform neoforge loader="21.1.200"
use curseforge jei channel=beta
target "out" path="./out"
"#,
        &server,
    )
    .await;

    assert_eq!(project.read("out/jei-neoforge-3.jar"), JAR);
}

#[tokio::test]
async fn curseforge_looks_up_beta_as_a_file_id() {
    let report = report_of(
        r#"
platform minecraft version="1.21.1"
platform neoforge loader="21.1.200"
use curseforge jei version=beta
target "out" path="./out"
"#,
        &curseforge_service(),
    )
    .await;

    assert_eq!(error_code(&report), "mcman::no_matching_version");
    assert_eq!(
        help_of(&report),
        "Write `channel=beta` instead of `version=beta`."
    );
}

#[tokio::test]
async fn paper_looks_up_alpha_as_a_minecraft_version() {
    let report = report_of(
        r#"
use papermc paper version=alpha
target "out" path="./out" type=server
"#,
        &paper_service(),
    )
    .await;

    assert_eq!(error_code(&report), "mcman::no_matching_version");
    assert_eq!(
        help_of(&report),
        "Write `channel=alpha` instead of `version=alpha`."
    );
}

#[tokio::test]
async fn curseforge_needs_a_key() {
    let project = ScratchProject::new(
        r#"
platform minecraft version="1.21.1"
use curseforge jei
target "out" path="./out"
"#,
    );

    let report = build_all(&project, LockfileReuse::Prefer)
        .await
        .expect_err("there is no key");

    assert_eq!(error_code(&report), "mcman::no_curseforge_key");
}

const BUILD_TOOLS_BUILD: &str = r#"{
    "number": 187,
    "url": "{server}/jenkins/job/BuildTools/187/",
    "artifacts": [{ "fileName": "BuildTools.jar", "relativePath": "BuildTools.jar" }]
}"#;

async fn locked_buildtools(manifest: &str) -> String {
    let server = FakeServer::start([
        ("/versions/1.21.1.json", r#"{ "name": "4330" }"#),
        (
            "/jenkins/job/BuildTools/lastSuccessfulBuild/api/json",
            BUILD_TOOLS_BUILD,
        ),
        ("/jenkins/job/BuildTools/187/artifact/BuildTools.jar", JAR),
    ]);
    let project = ScratchProject::new(manifest);
    let mut context = project.context().await;
    context.api_urls.buildtools = server.url.clone();
    let loaded = Project::load(project.path("mcman.kdl"))
        .await
        .expect("the manifest loads");

    update_lockfile(
        &context,
        &loaded,
        &LockfileReuse::Prefer,
        &TaskReporter::open(),
    )
    .await
    .expect("the entries resolve");

    let lockfile = project.read("mcman.lock");
    let entry = lockfile
        .lines()
        .find(|line| line.trim_start().starts_with("use buildtools"))
        .expect("a locked buildtools entry");

    entry.trim().to_owned()
}

#[tokio::test]
async fn buildtools_takes_the_build_of_platform_spigot() {
    let declared = locked_buildtools(
        r#"
platform minecraft version="1.21.1"
platform spigot build="4200"
use buildtools
target smp path="./smp" type=server
"#,
    )
    .await;
    let its_own = locked_buildtools(
        r#"
platform minecraft version="1.21.1"
platform spigot build="4200"
use buildtools version="1.21.1"
target smp path="./smp" type=server
"#,
    )
    .await;

    assert!(declared.contains(r#"build="4200""#), "{declared}");
    assert!(its_own.contains(r#"build="4330""#), "{its_own}");
}

#[tokio::test]
async fn buildtools_builds_craftbukkit_when_asked() {
    let locked = locked_buildtools(
        r#"
platform minecraft version="1.21.1"
use buildtools craftbukkit
target smp path="./smp" type=server
"#,
    )
    .await;

    assert!(locked.contains("use buildtools craftbukkit"), "{locked}");
}

const NEOFORGE_METADATA: &str = r"<metadata><versioning><versions>
    <version>21.1.9</version>
    <version>21.1.10</version>
    <version>21.1.11-beta</version>
    <version>21.4.1</version>
</versions></versioning></metadata>";

const FORGE_METADATA: &str = r"<metadata><versioning><versions>
    <version>1.4.7-6.6.2.534</version>
    <version>1.7.10-10.13.4.1614-1.7.10</version>
    <version>1.20.1-47.4.0</version>
    <version>1.20.1-47.4.32</version>
</versions></versioning></metadata>";

const FORGE_PROMOTIONS: &str = r#"{ "promos": { "1.20.1-latest": "47.4.32" } }"#;

fn server_installers() -> FakeServer {
    FakeServer::start([
        ("/net/neoforged/neoforge/maven-metadata.xml", NEOFORGE_METADATA),
        ("/net/neoforged/neoforge/21.1.10/neoforge-21.1.10-installer.jar", JAR),
        (
            "/net/neoforged/neoforge/21.1.10/neoforge-21.1.10-installer.jar.sha1",
            JAR_SHA1,
        ),
        (
            "/net/neoforged/neoforge/21.1.9/neoforge-21.1.9-installer.jar",
            JAR,
        ),
        (
            "/net/neoforged/neoforge/21.1.9/neoforge-21.1.9-installer.jar.sha1",
            JAR_SHA1,
        ),
        ("/net/minecraftforge/forge/maven-metadata.xml", FORGE_METADATA),
        (
            "/net/minecraftforge/forge/promotions_slim.json",
            FORGE_PROMOTIONS,
        ),
        (
            "/net/minecraftforge/forge/1.20.1-47.4.32/forge-1.20.1-47.4.32-installer.jar",
            JAR,
        ),
        (
            "/net/minecraftforge/forge/1.20.1-47.4.32/forge-1.20.1-47.4.32-installer.jar.sha1",
            JAR_SHA1,
        ),
        (
            "/net/minecraftforge/forge/1.7.10-10.13.4.1614-1.7.10/forge-1.7.10-10.13.4.1614-1.7.10-installer.jar",
            JAR,
        ),
        (
            "/net/minecraftforge/forge/1.7.10-10.13.4.1614-1.7.10/forge-1.7.10-10.13.4.1614-1.7.10-installer.jar.sha1",
            JAR_SHA1,
        ),
    ])
}

async fn lockfile_of(manifest: &str, server: &FakeServer) -> miette::Result<String> {
    let project = ScratchProject::new(manifest);
    let mut context = project.context().await;
    context.api_urls.forge_files = server.url.clone();
    context.api_urls.forge_maven = server.url.clone();
    context.api_urls.neoforge_maven = server.url.clone();
    let loaded = Project::load(project.path("mcman.kdl")).await?;

    update_lockfile(
        &context,
        &loaded,
        &LockfileReuse::Prefer,
        &TaskReporter::open(),
    )
    .await?;

    Ok(project.read("mcman.lock"))
}

#[tokio::test]
async fn neoforge_takes_the_version_of_the_platform() {
    let lockfile = lockfile_of(
        r#"
platform minecraft version="1.21.1"
platform neoforge loader="21.1.9"
use neoforge server
target smp path="./smp" type=server
"#,
        &server_installers(),
    )
    .await
    .expect("the entries resolve");

    assert!(
        lockfile.contains(r#"use neoforge server version="21.1.9""#),
        "{lockfile}"
    );
    assert!(
        lockfile.contains("neoforge-21.1.9-installer.jar"),
        "{lockfile}"
    );
}

#[tokio::test]
async fn neoforge_without_a_platform_takes_the_latest_stable_version() {
    let lockfile = lockfile_of(
        r#"
platform minecraft version="1.21.1"
use neoforge server
target smp path="./smp" type=server
"#,
        &server_installers(),
    )
    .await
    .expect("the entries resolve");

    assert!(
        lockfile.contains(r#"use neoforge server version="21.1.10""#),
        "{lockfile}"
    );
}

#[tokio::test]
async fn forge_without_a_platform_takes_the_latest_version() {
    let lockfile = lockfile_of(
        r#"
platform minecraft version="1.20.1"
use forge server
target smp path="./smp" type=server
"#,
        &server_installers(),
    )
    .await
    .expect("the entries resolve");

    assert!(
        lockfile.contains(r#"use forge server version="47.4.32""#),
        "{lockfile}"
    );
}

#[tokio::test]
async fn forge_finds_the_old_versions_named_with_minecraft_twice() {
    let lockfile = lockfile_of(
        r#"
platform minecraft version="1.7.10"
use forge server version="10.13.4.1614"
target smp path="./smp" type=server
"#,
        &server_installers(),
    )
    .await
    .expect("the entries resolve");

    assert!(
        lockfile.contains("forge-1.7.10-10.13.4.1614-1.7.10-installer.jar"),
        "{lockfile}"
    );
}

#[tokio::test]
async fn forge_refuses_a_version_that_was_never_published() {
    let report = report_of(
        r#"
platform minecraft version="1.20.1"
use forge server version="47.9.9"
target smp path="./smp" type=server
"#,
        &server_installers(),
    )
    .await;

    assert!(format!("{report:?}").contains("Forge 47.9.9"), "{report:?}");
}

#[tokio::test]
async fn a_forge_version_from_before_the_installers_is_said_to_have_none() {
    let report = report_of(
        r#"
platform minecraft version="1.4.7"
use forge server version="6.6.2.534"
target smp path="./smp" type=server
"#,
        &server_installers(),
    )
    .await;

    assert!(
        format!("{report:?}").contains("there is no installer for Forge 6.6.2.534"),
        "{report:?}"
    );
}

#[cfg(unix)]
#[tokio::test]
async fn a_folder_a_build_leaves_is_installed_without_the_logs_of_its_downloads() {
    let server = FakeServer::start([("/tool.jar", JAR)]);
    let manifest = r#"
package server {
    use download "SERVER/tool.jar" path="tool.jar"
    build {
        execute "sh -c 'mkdir libraries && cp ../tool.jar libraries/a.jar && echo run > run.sh && echo log > tool.jar.log'" cd="out"
    }
    select "out" "."
}
target smp path="./smp" type=server
"#
    .replace("SERVER", &server.url);

    let project = built(&manifest, &server).await;

    assert_eq!(project.read("smp/run.sh"), "run\n");
    assert_eq!(project.read("smp/libraries/a.jar"), JAR);
    assert!(!project.path("smp/tool.jar.log").exists());
}

const FABRIC_CLIENT_PROFILE: &str = r#"{"id":"fabric-loader-0.16.10-1.21.1","inheritsFrom":"1.21.1","releaseTime":"2026-01-01T00:00:00+0000","time":"2026-01-01T00:00:00+0000","type":"release","mainClass":"net.fabricmc.loader.impl.launch.knot.KnotClient","arguments":{"game":[],"jvm":[]},"libraries":[{"name":"net.fabricmc:intermediary:1.21.1","url":"{server}/maven/"}]}"#;

const MINECRAFT_VERSIONS: &str = r#"{"latest":{"release":"1.21.1","snapshot":"1.21.1"},"versions":[{"id":"1.21.1","type":"release","url":"{server}/1.21.1.json","sha1":"0","releaseTime":"2024-08-08T12:24:45+00:00"}]}"#;

const FABRIC_CLIENT: &str = r#"
platform minecraft version="1.21.1"
use fabric client loader="0.16.10"
target game path="./game" type=client
"#;

fn fabric_client_service() -> FakeServer {
    FakeServer::start([
        (
            "/v2/versions/loader/1.21.1/0.16.10/profile/json",
            FABRIC_CLIENT_PROFILE,
        ),
        (
            "/maven/net/fabricmc/intermediary/1.21.1/intermediary-1.21.1.jar",
            JAR,
        ),
        ("/mc/game/version_manifest_v2.json", MINECRAFT_VERSIONS),
    ])
}

#[tokio::test]
async fn a_fabric_client_is_a_version_and_its_libraries_in_a_game_folder() {
    let server = fabric_client_service();

    let project = built(FABRIC_CLIENT, &server).await;

    assert_eq!(
        project
            .read("game/versions/fabric-loader-0.16.10-1.21.1/fabric-loader-0.16.10-1.21.1.json"),
        FABRIC_CLIENT_PROFILE
            .replace("{server}", &server.url)
            .replace("2026-01-01T00:00:00+0000", "2024-08-08T12:24:45+00:00")
    );
    assert_eq!(
        project.read("game/libraries/net/fabricmc/intermediary/1.21.1/intermediary-1.21.1.jar"),
        JAR
    );
    let lockfile = project.read("mcman.lock");
    assert!(
        lockfile.contains(r#"use fabric client loader="0.16.10""#),
        "{lockfile}"
    );
}

#[tokio::test]
async fn updating_a_fabric_client_with_nothing_new_leaves_the_lockfile_as_it_was() {
    let server = fabric_client_service();
    let project = built(FABRIC_CLIENT, &server).await;
    let locked = project.read("mcman.lock");
    let served_later = FABRIC_CLIENT_PROFILE
        .replace("{server}", &server.url)
        .replace("2026-01-01T00:00:00+0000", "2026-01-01T00:00:07+0000");
    let later = FakeServer::start_with_files(
        [],
        [(
            "/v2/versions/loader/1.21.1/0.16.10/profile/json",
            served_later.into_bytes(),
        )],
    );
    let mut context = project.context().await;
    context.api_urls.fabric_meta = later.url.clone();
    context.api_urls.mojang_meta = server.url.clone();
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
async fn neoforge_and_forge_clients_are_installed_by_their_installers() {
    let installer = forge_installer("installServer installClient");
    let server = forge_publishing(installer);

    let lockfile = lockfile_of(
        r#"
platform minecraft version="1.20.1"
use forge client
target game path="./game" type=client
"#,
        &server,
    )
    .await
    .expect("the entries resolve");

    for wanted in [
        r#"use forge client version="47.4.32""#,
        "--installClient",
        "launcher_profiles.json",
    ] {
        assert!(lockfile.contains(wanted), "{wanted}: {lockfile}");
    }

    let lockfile = lockfile_of(
        r#"
platform minecraft version="1.21.1"
use neoforge client
target game path="./game" type=client
"#,
        &server_installers(),
    )
    .await
    .expect("the entries resolve");

    assert!(lockfile.contains("--installClient"), "{lockfile}");
}

#[tokio::test]
async fn a_forge_installer_without_a_client_install_on_the_command_line_is_refused() {
    let server = forge_publishing(forge_installer("installServer"));

    let report = report_of(
        r#"
platform minecraft version="1.20.1"
use forge client
target game path="./game" type=client
"#,
        &server,
    )
    .await;

    let report = format!("{report:?}");
    assert!(
        report.contains("Forge 47.4.32") && report.contains("from its window"),
        "{report}"
    );
}

fn forge_installer(command_line: &str) -> Vec<u8> {
    let mut installer = ZipWriter::new(Cursor::new(Vec::new()));
    installer
        .start_file(
            "net/minecraftforge/installer/SimpleInstaller.class",
            FileOptions::default(),
        )
        .expect("an entry");
    installer
        .write_all(command_line.as_bytes())
        .expect("the entry's bytes");

    installer.finish().expect("a jar").into_inner()
}

fn forge_publishing(installer: Vec<u8>) -> FakeServer {
    let mut sha1 = ChecksumHasher::new([ChecksumAlgorithm::Sha1]);
    sha1.update(&installer);
    let sha1 = sha1.finish();
    let (_, digest) = sha1.strongest();

    FakeServer::start_with_files(
        [
            (
                "/net/minecraftforge/forge/maven-metadata.xml",
                FORGE_METADATA,
            ),
            (
                "/net/minecraftforge/forge/promotions_slim.json",
                FORGE_PROMOTIONS,
            ),
        ],
        [
            (
                "/net/minecraftforge/forge/1.20.1-47.4.32/forge-1.20.1-47.4.32-installer.jar",
                installer,
            ),
            (
                "/net/minecraftforge/forge/1.20.1-47.4.32/forge-1.20.1-47.4.32-installer.jar.sha1",
                digest.to_owned().into_bytes(),
            ),
        ],
    )
}
