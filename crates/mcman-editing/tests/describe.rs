mod common;

use common::building::build_all_with;
use std::{path::Path, process::Command};

use mcman_edit::{kdl::KdlPack, Entry, PackDocument};
use mcman_editing::{
    describe::{self, describer, listed_addons, DescriptionKey, Support},
    lock::locked_versions,
    releases::ListedChannel,
};
use mcman_io::checksum::ChecksumAlgorithm;
use mcman_kdl::KdlNode;
use mcman_model::{
    addons::{AddonKind, AddonSource},
    manifest::Line,
};
use mcman_resolve::{context::AppContext, reuse::LockfileReuse};
use mcman_test_support::{fake_server::FakeServer, scratch_project::ScratchProject};
use url::Url;

const PROJECTS: &str = r#"[{"id":"AANobbMI","slug":"sodium","title":"Sodium","description":"Fast rendering","client_side":"required","server_side":"unsupported","game_versions":[],"loaders":[],"versions":[],"icon_url":"{server}/sodium.png"},{"id":"P7dR8mSH","slug":"fabric-api","title":"Fabric API","description":"","client_side":"optional","server_side":"optional","game_versions":[],"loaders":[],"versions":[]}]"#;
const MODRINTH_VERSION: &str = r#"{"id":"OldSod13","project_id":"AANobbMI","name":"Sodium 0.8.13","version_number":"0.8.13","version_type":"beta","date_published":"2026-08-28T10:00:00Z","game_versions":[],"loaders":[],"files":[],"dependencies":[],"changelog":"faster"}"#;
const MODS: &str = r#"{"data":[{"id":238222,"slug":"jei","name":"JEI","classId":6,"summary":"Item list","logo":{"url":"{server}/jei.png","thumbnailUrl":"{server}/jei-small.png"}},{"id":32274,"slug":"journeymap","name":"JourneyMap","classId":6}]}"#;
const FILES: &str = r#"{"data":[{"id":100,"modId":238222,"fileName":"jei-1.0.jar","fileLength":1,"displayName":"JEI 1.0","releaseType":2,"fileDate":"2026-10-01T00:00:00Z"},{"id":200,"modId":32274,"fileName":"journeymap-6.jar","fileLength":1}]}"#;
const HANGAR_PROJECT: &str = r#"{"name":"ViaVersion","namespace":{"owner":"ViaVersion","slug":"ViaVersion"},"description":"Newer clients","stats":{"downloads":1},"avatarUrl":"{server}/via.png"}"#;
const HANGAR_VERSION: &str = r#"{"name":"5.0.0","downloads":{},"createdAt":"2026-09-01T00:00:00Z","description":"notes","channel":{"name":"Release"}}"#;
const SPIGET_RESOURCE: &str = include_str!("../../mcman-ops/tests/fixtures/spiget-resource.json");
const SPIGET_VERSION: &str =
    include_str!("../../mcman-ops/tests/fixtures/spiget-newest-version.json");
const REPOSITORY: &str = r#"{"full_name":"owner/repo","description":"A plugin","stargazers_count":1,"license":null,"owner":{"login":"owner","avatar_url":"{server}/owner.png"},"homepage":null}"#;
const RELEASE: &str = r#"{"tag_name":"v1","assets":[],"published_at":"2026-07-01T00:00:00Z","body":"first","html_url":"https://github.com/owner/repo/releases/tag/v1"}"#;

fn services() -> FakeServer {
    FakeServer::start([
        ("/v2/projects", PROJECTS),
        ("/v2/version/OldSod13", MODRINTH_VERSION),
        ("/curseforge/mods", MODS),
        ("/curseforge/mods/files", FILES),
        ("/hangar/projects/ViaVersion", HANGAR_PROJECT),
        ("/hangar/projects/ViaVersion/versions/5.0.0", HANGAR_VERSION),
        ("/spiget/resources/6245", SPIGET_RESOURCE),
        ("/spiget/resources/6245/versions/644618", SPIGET_VERSION),
        ("/github/repos/owner/repo", REPOSITORY),
        ("/github/repos/owner/repo/releases/tags/v1", RELEASE),
    ])
}

async fn context_of(project: &ScratchProject, server: &FakeServer) -> AppContext {
    let mut context = project.context().await;
    context.api_urls.modrinth = server.url.clone();
    context.api_urls.curseforge = format!("{}/curseforge", server.url);
    context.api_urls.hangar = format!("{}/hangar", server.url);
    context.api_urls.spiget = format!("{}/spiget", server.url);
    context.api_urls.github = format!("{}/github", server.url);
    context.credentials.curseforge_api_key = Some("a-test-key".to_owned());

    context
}

fn addon(line: &str) -> AddonSource {
    match Line::read(&line.parse::<KdlNode>().expect("a node")) {
        Some(Line::Use(addon)) => addon.source,
        other => panic!("{line}: {other:?}"),
    }
}

fn paths(requests: &[String]) -> Vec<&str> {
    let mut paths: Vec<&str> = requests
        .iter()
        .map(|request| request.split('?').next().unwrap_or(request))
        .collect();
    paths.sort_unstable();

    paths
}

struct Expected {
    line: &'static str,
    title: &'static str,
    version: Option<&'static str>,
    page: Option<&'static str>,
}

const fn expected(
    line: &'static str,
    title: &'static str,
    version: Option<&'static str>,
    page: Option<&'static str>,
) -> Expected {
    Expected {
        line,
        title,
        version,
        page,
    }
}

const EVERY_TYPE: &[Expected] = &[
    expected(
        "use modrinth sodium version=OldSod13",
        "Sodium",
        Some("0.8.13"),
        Some("https://modrinth.com/project/sodium"),
    ),
    expected(
        "use curseforge \"238222\" version=\"100\"",
        "JEI",
        Some("JEI 1.0"),
        Some("https://www.curseforge.com/minecraft/mc-mods/jei"),
    ),
    expected(
        "use hangar ViaVersion version=\"5.0.0\"",
        "ViaVersion",
        Some("5.0.0"),
        Some("https://hangar.papermc.io/ViaVersion/ViaVersion"),
    ),
    expected(
        "use spigot 6245 version=\"644618\"",
        "PlaceholderAPI",
        Some("2.12.3"),
        Some("https://www.spigotmc.org/resources/6245/"),
    ),
    expected(
        "use github \"owner/repo\" tag=v1",
        "owner/repo",
        Some("v1"),
        Some("https://github.com/owner/repo"),
    ),
    expected(
        "use maven org.slf4j slf4j-api version=\"2.0.9\"",
        "org.slf4j:slf4j-api",
        Some("2.0.9"),
        Some("https://central.sonatype.com/artifact/org.slf4j/slf4j-api"),
    ),
    expected(
        "use papermc paper version=\"1.21.1\" build=\"133\"",
        "Paper",
        Some("1.21.1 #133"),
        None,
    ),
    expected(
        "use buildtools version=\"1.21.1\" build=\"5\"",
        "Spigot",
        Some("1.21.1 #5"),
        None,
    ),
    expected("use buildtools craftbukkit", "CraftBukkit", None, None),
    expected(
        "use fabric server loader=\"0.16.0\"",
        "Fabric",
        Some("0.16.0"),
        None,
    ),
    expected(
        "use jenkins \"https://ci.example.com\" job=\"Tools/Thing\" build=\"133\"",
        "Tools/Thing",
        Some("#133"),
        Some("https://ci.example.com/job/Tools/job/Thing/"),
    ),
    expected(
        "use git \"https://example.com/o/tool.git\" rev=\"0123456789012345678901234567890123456789\"",
        "tool",
        Some("0123456"),
        Some("https://example.com/o/tool.git"),
    ),
    expected(
        "use download \"https://example.com/files/a.jar\"",
        "a.jar",
        None,
        None,
    ),
    expected(
        "use file \"./files/options.txt\"",
        "files/options.txt",
        None,
        None,
    ),
    expected("use folder \"./config\"", "config", None, None),
    expected(
        "use neoforge server version=\"21.1.9\"",
        "NeoForge",
        Some("21.1.9"),
        None,
    ),
    expected("use forge server version=\"47.4.0\"", "Forge", Some("47.4.0"), None),
];

fn a_pack() -> Vec<AddonSource> {
    [
        "use modrinth sodium",
        "use modrinth fabric-api",
        "use curseforge jei version=\"100\"",
        "use curseforge journeymap version=\"200\"",
        "use hangar ViaVersion",
        "use github \"owner/repo\"",
        "use maven org.slf4j slf4j-api",
        "use papermc paper",
        "use jenkins \"https://ci.example.com\" job=Thing",
        "use git \"https://example.com/o/tool.git\"",
        "use download \"https://example.com/files/a.jar\"",
        "use file \"./files/options.txt\"",
    ]
    .map(addon)
    .to_vec()
}

fn git(folder: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .current_dir(folder)
        .output()
        .expect("git runs");
    assert!(output.status.success(), "{args:?}: {output:?}");

    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

#[tokio::test]
async fn every_type_of_addon_is_described_by_its_service() {
    let server = services();
    let project = ScratchProject::new("");
    let context = context_of(&project, &server).await;

    for wanted in EVERY_TYPE {
        let addon = addon(wanted.line);
        let info = describer(&addon).info(&context).await.expect(wanted.line);
        let held = describer(&addon)
            .version_info(&context)
            .await
            .expect(wanted.line);

        assert_eq!(info.title, wanted.title, "{}", wanted.line);
        assert_eq!(
            info.page.as_ref().map(Url::as_str),
            wanted.page,
            "{}",
            wanted.line
        );
        assert_eq!(
            held.map(|held| held.name).as_deref(),
            wanted.version,
            "{}",
            wanted.line
        );
    }
    for kind in AddonKind::ALL {
        let is_covered = EVERY_TYPE
            .iter()
            .any(|wanted| addon(wanted.line).kind() == *kind);
        assert!(is_covered, "{kind:?}");
    }
    let sodium = addon("use modrinth sodium version=OldSod13");
    let info = describer(&sodium).info(&context).await.unwrap();
    let held = describer(&sodium).version_info(&context).await.unwrap();
    let held = held.expect("an exact version");
    assert_eq!(info.summary.as_deref(), Some("Fast rendering"));
    assert_eq!(
        (info.client, info.server),
        (Some(Support::Required), Some(Support::Unsupported))
    );
    assert_eq!(held.channel, Some(ListedChannel::Beta));
    assert_eq!(held.changelog.as_deref(), Some("faster"));
}

const UNPINNED: [&str; 10] = [
    "use modrinth sodium",
    "use curseforge jei channel=beta",
    "use hangar ViaVersion",
    "use github \"owner/repo\"",
    "use maven org.slf4j slf4j-api",
    "use papermc paper",
    "use buildtools",
    "use fabric server",
    "use jenkins \"https://ci.example.com\" job=Thing",
    "use git \"https://example.com/o/tool.git\"",
];

#[tokio::test]
async fn a_pack_is_described_in_as_few_requests_as_its_services_take() {
    let server = services();
    let project = ScratchProject::new("");
    let mut context = context_of(&project, &server).await;
    for line in UNPINNED {
        let held = describer(&addon(line)).version_info(&context).await;
        assert!(held.unwrap().is_none(), "{line}");
    }
    assert!(server.requests().is_empty(), "{:?}", server.requests());

    let found = listed_addons(&context, &a_pack()).await;

    assert_eq!(
        paths(&server.requests()),
        [
            "/curseforge/mods",
            "/curseforge/mods/files",
            "/hangar/projects/ViaVersion",
            "/v2/projects",
        ]
    );
    let title = |line: &str| {
        let described = found.get(&DescriptionKey::of(&addon(line)))?.as_ref()?;

        Some(described.title.clone())
    };
    assert_eq!(
        title("use modrinth fabric-api").as_deref(),
        Some("Fabric API")
    );
    assert_eq!(title("use github \"owner/repo\""), None);

    context.credentials.github_token = Some("a-test-token".to_owned());
    listed_addons(&context, &[addon("use github \"owner/repo\"")]).await;
    assert!(paths(&server.requests()).contains(&"/github/repos/owner/repo"));

    let failing = services();
    failing.stop_serving("/curseforge/mods/files");
    failing.stop_serving("/v2/projects");
    let context = context_of(&project, &failing).await;
    let found = describe::all(&context, &a_pack()[..4]).await;
    assert_eq!(
        paths(&failing.requests()),
        ["/curseforge/mods/files", "/v2/projects"]
    );
    assert!(found.len() == 4 && found.values().all(Option::is_none));
}

#[tokio::test]
async fn versions_come_from_the_lockfile_which_describing_leaves_alone() {
    let project = ScratchProject::new("");
    project.write("repository/readme.txt", "hello");
    let repository = project.path("repository");
    git(&repository, &["init", "--quiet"]);
    git(&repository, &["add", "."]);
    git(&repository, &["commit", "--quiet", "-m", "one"]);
    let commit = git(&repository, &["rev-parse", "HEAD"]);
    let jar = b"jar bytes";
    let version = format!(
        r#"{{"id":"OldSod13","project_id":"AANobbMI","name":"Sodium","version_number":"0.8.13","version_type":"release","date_published":"2026-08-28T10:00:00Z","game_versions":["1.21.1"],"loaders":["fabric"],"dependencies":[],"files":[{{"url":"{{server}}/sodium.jar","filename":"sodium.jar","primary":true,"size":{},"hashes":{{"sha1":"{}","sha512":"{}"}}}}]}}"#,
        jar.len(),
        ChecksumAlgorithm::Sha1.digest(jar),
        ChecksumAlgorithm::Sha512.digest(jar),
    );
    let server = FakeServer::start([
        ("/v2/projects", PROJECTS),
        ("/v2/project/sodium/version", answer(format!("[{version}]"))),
        ("/v2/versions", answer(format!("[{version}]"))),
        ("/v2/version/OldSod13", answer(version)),
        ("/sodium.jar", "jar bytes"),
    ]);
    let manifest = format!(
        "platform minecraft version=\"1.21.1\"\nplatform fabric loader=\"0.16.0\"\ndir mods {{\n    use modrinth sodium\n}}\nuse git \"{}\" path=\"tool\"\ntarget out path=\"./out\" type=server\n",
        repository.display()
    );
    project.write("mcman.kdl", &manifest);
    let context = context_of(&project, &server).await;
    build_all_with(&project, &context, LockfileReuse::Prefer)
        .await
        .expect("the build");
    let before = project.read("mcman.lock");
    let path = project.path("mcman.kdl");
    let mut entries = KdlPack::parse(path.clone(), String::new(), manifest)
        .expect("the manifest parses")
        .entries();
    locked_versions(&path).unwrap().fill(&mut entries);
    let mut on = Vec::new();

    for addon in Entry::walk(&entries).filter_map(Entry::addon) {
        let held = describer(addon).version_info(&context).await.unwrap();
        on.push(held.map(|held| held.name));
    }
    build_all_with(&project, &context, LockfileReuse::Prefer)
        .await
        .expect("the second build");

    assert_eq!(
        on,
        [Some("0.8.13".to_owned()), Some(commit[..7].to_owned())]
    );
    assert_eq!(project.read("mcman.lock"), before);
}

fn answer(body: String) -> &'static str {
    Box::leak(body.into_boxed_str())
}
