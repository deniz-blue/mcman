mod common;

use common::building::build_all_with;
use std::path::PathBuf;

use mcman_edit::{Edit, EntryKind, InsertionPoint};
use mcman_editing::{
    additions::plan_addition,
    find::{self, open, FindRequest, NextStep, SearchResult},
    open::open_pack,
    project_page::{self, Need, PageRequest},
    releases::ListedChannel,
    save::{plan_save, write_changes},
    source_kind::SourceKind,
};
use mcman_io::checksum::ChecksumAlgorithm;
use mcman_model::addons::AddonSource;
use mcman_model::project_kind::ProjectKind;
use mcman_ops::convert::pack_file::pack_at;
use mcman_resolve::{context::AppContext, reuse::LockfileReuse};
use mcman_test_support::{fake_server::FakeServer, scratch_project::ScratchProject};

#[derive(Clone, Copy, Debug)]
enum Format {
    Kdl,
    Packwiz,
}

struct Pack {
    project: ScratchProject,
    format: Format,
}

impl Pack {
    fn new(format: Format, platforms: &str) -> Self {
        let folder = if platforms.contains("paper") {
            "plugins"
        } else {
            "mods"
        };
        let manifest = match format {
            Format::Kdl => format!(
                "platform minecraft version=\"1.21.1\"\n{platforms}\ndir {folder} {{\n}}\ntarget out path=\"./out\" type=server\n"
            ),
            Format::Packwiz => format!(
                "platform minecraft version=\"1.21.1\"\n{platforms}\ninclude packwiz \"./pack/pack.toml\"\ntarget out path=\"./out\" type=server\n"
            ),
        };
        let project = ScratchProject::new(&manifest);
        project.write("files/options.txt", "gamma:1.0\n");

        if matches!(format, Format::Packwiz) {
            let index = "hash-format = \"sha256\"\n";
            project.write("pack/index.toml", index);
            project.write(
                "pack/pack.toml",
                &format!(
                    "name = \"P\"\npack-format = \"packwiz:1.1.0\"\n[index]\nfile = \"index.toml\"\nhash-format = \"sha256\"\nhash = \"{}\"\n[versions]\nminecraft = \"1.21.1\"\nneoforge = \"21.1.249\"\n",
                    ChecksumAlgorithm::Sha256.digest(index.as_bytes())
                ),
            );
        }

        Self { project, format }
    }

    fn root(&self) -> PathBuf {
        match self.format {
            Format::Kdl => self.project.path(""),
            Format::Packwiz => self.project.path("pack"),
        }
    }

    async fn found(
        &self,
        context: &AppContext,
        source: SourceKind,
        kind: ProjectKind,
        text: &str,
    ) -> Vec<SearchResult> {
        let file = pack_at(&self.root()).unwrap();
        let request = FindRequest {
            header: open_pack(file).unwrap().document.header(),
            kind: Some(kind),
            source,
            text: text.to_owned(),
            root: self.root(),
        };

        find::search(context, &request).await.unwrap()
    }

    async fn add(&self, context: &AppContext, kind: ProjectKind, addon: AddonSource) {
        let file = pack_at(&self.root()).unwrap();
        let mut pack = open_pack(file.clone()).unwrap();
        let folder = kind.install_folder(addon.kind());
        let document = pack.document.as_ref();
        let place = InsertionPoint::End;
        let planned = plan_addition(context, document, &addon, &place, kind)
            .await
            .unwrap();
        let directory = pack
            .document
            .entries()
            .into_iter()
            .find(|entry| entry.kind == EntryKind::Directory && entry.name == folder);

        for addon in planned.into_iter().flatten() {
            let place = match &directory {
                Some(directory) => InsertionPoint::Into(directory.id.clone()),
                None => InsertionPoint::End,
            };
            pack.document
                .apply(&Edit::Add {
                    place,
                    addon: Box::new(addon),
                })
                .unwrap();
        }
        let plan = plan_save(context, &file, pack.document.as_ref())
            .await
            .unwrap();
        assert_eq!(plan.lock_problem, None);
        write_changes(&plan.changes).await.unwrap();
    }

    async fn builds_to(&self, context: &AppContext, folder: &str, prefix: &str) {
        build_all_with(&self.project, context, LockfileReuse::Prefer)
            .await
            .unwrap();
        let folder = self.project.path("out").join(folder);
        let names: Vec<String> = std::fs::read_dir(&folder)
            .unwrap_or_else(|error| panic!("{}: {error}", folder.display()))
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();

        assert!(
            names.iter().any(|name| name.starts_with(prefix)),
            "{names:?} lacks {prefix}"
        );
    }
}

fn addon_titled(found: &[SearchResult], title: &str) -> AddonSource {
    let found = found
        .iter()
        .find(|found| found.title.contains(title))
        .unwrap_or_else(|| panic!("no {title} in {found:?}"));

    match &found.next_step {
        NextStep::Add(addon) => addon.clone(),
        other => panic!("{other:?}"),
    }
}

const NEOFORGE: &str = "platform neoforge loader=\"21.1.249\"";

async fn into_both_formats(source: SourceKind, text: &str, title: &str, file_prefix: &str) {
    for format in [Format::Kdl, Format::Packwiz] {
        let pack = Pack::new(format, NEOFORGE);
        let context = pack.project.context().await;
        let found = pack.found(&context, source, ProjectKind::Mod, text).await;

        pack.add(&context, ProjectKind::Mod, addon_titled(&found, title))
            .await;
        pack.builds_to(&context, "mods", file_prefix).await;
    }
}

#[tokio::test]
#[ignore = "talks to the real services"]
async fn modrinth() {
    into_both_formats(SourceKind::Modrinth, "appleskin", "AppleSkin", "appleskin").await;
}

#[tokio::test]
#[ignore = "talks to the real services"]
async fn maven() {
    into_both_formats(
        SourceKind::Maven,
        "org.slf4j:slf4j-api",
        "2.0.9",
        "slf4j-api",
    )
    .await;
}

#[tokio::test]
#[ignore = "talks to the real services"]
async fn a_url() {
    let url = "https://repo1.maven.org/maven2/org/slf4j/slf4j-api/2.0.9/slf4j-api-2.0.9.jar";

    into_both_formats(SourceKind::Url, url, "slf4j-api-2.0.9.jar", "slf4j-api").await;
}

#[tokio::test]
async fn a_release_link_names_the_jar_beside_its_checksum() {
    let server = FakeServer::start([(
        "/repos/o/r/releases/tags/v1",
        r#"{"tag_name":"v1","published_at":null,"body":null,"assets":[
            {"name":"mod.jar","size":1,"browser_download_url":"{server}/mod.jar","digest":null},
            {"name":"mod.jar.sha256","size":1,"browser_download_url":"{server}/mod.jar.sha256","digest":null}
        ]}"#,
    )]);
    let pack = Pack::new(Format::Kdl, NEOFORGE);
    let mut context = pack.project.context().await;
    context.api_urls.github = server.url.clone();

    let found = pack
        .found(
            &context,
            SourceKind::GitHub,
            ProjectKind::Mod,
            "https://github.com/o/r/releases/tag/v1",
        )
        .await;

    let NextStep::Add(AddonSource::GitHub(github)) = &found[0].next_step else {
        panic!("{found:?}")
    };
    assert_eq!(github.asset.as_deref(), Some("mod.jar"));
}

#[tokio::test]
#[ignore = "talks to the real services"]
async fn github() {
    for format in [Format::Kdl, Format::Packwiz] {
        let pack = Pack::new(format, NEOFORGE);
        let context = pack.project.context().await;
        let repository = pack
            .found(
                &context,
                SourceKind::GitHub,
                ProjectKind::Mod,
                "EssentialsX/Essentials",
            )
            .await;
        let NextStep::Open(releases) = &repository[0].next_step else {
            panic!("{repository:?}")
        };
        let releases = open(&context, releases).await.unwrap();
        let NextStep::Open(assets) = &releases[0].next_step else {
            panic!("{releases:?}")
        };
        let assets = open(&context, assets).await.unwrap();

        pack.add(&context, ProjectKind::Mod, addon_titled(&assets, "Spawn"))
            .await;
        pack.builds_to(&context, "mods", "EssentialsXSpawn").await;
    }
}

#[tokio::test]
#[ignore = "talks to the real services"]
async fn hangar() {
    let pack = Pack::new(Format::Kdl, "platform paper");
    let context = pack.project.context().await;
    let found = pack
        .found(
            &context,
            SourceKind::Hangar,
            ProjectKind::Plugin,
            "https://hangar.papermc.io/ViaVersion/ViaVersion",
        )
        .await;

    pack.add(
        &context,
        ProjectKind::Plugin,
        addon_titled(&found, "ViaVersion"),
    )
    .await;
    pack.builds_to(&context, "plugins", "ViaVersion").await;
}

#[tokio::test]
async fn a_loader_is_offered_as_a_server_and_as_a_client() {
    for (source, name) in [
        (SourceKind::Fabric, "Fabric"),
        (SourceKind::NeoForge, "NeoForge"),
        (SourceKind::Forge, "Forge"),
    ] {
        let pack = Pack::new(Format::Kdl, "platform neoforge");
        let context = pack.project.context().await;
        let found = pack.found(&context, source, ProjectKind::Mod, "").await;
        let titles: Vec<&str> = found.iter().map(|found| found.title.as_str()).collect();

        assert_eq!(titles, [format!("{name} server"), format!("{name} client")]);
        let client = addon_titled(&found, &format!("{name} client"));
        assert_eq!(client.kind().runs_only_on(), None);
        assert_eq!(client.name(), "client", "{client:?}");
    }
}

#[tokio::test]
#[ignore = "talks to the real services"]
async fn server_jars() {
    for (platforms, source, title, prefix) in [
        ("platform paper", SourceKind::PaperMc, "paper", "paper"),
        (
            "platform fabric loader=\"0.16.14\"",
            SourceKind::Fabric,
            "Fabric server",
            "fabric",
        ),
    ] {
        let pack = Pack::new(Format::Kdl, platforms);
        let context = pack.project.context().await;
        let found = pack.found(&context, source, ProjectKind::Mod, "").await;

        pack.add(&context, ProjectKind::Mod, addon_titled(&found, title))
            .await;
        pack.builds_to(&context, "", prefix).await;
    }
}

#[tokio::test]
#[ignore = "talks to the real services"]
async fn an_empty_search_lists_the_most_downloaded_first() {
    let context = Pack::new(Format::Kdl, "platform neoforge")
        .project
        .context()
        .await;

    for (source, platforms) in [
        (SourceKind::Modrinth, "platform neoforge"),
        (SourceKind::Hangar, "platform paper"),
    ] {
        let pack = Pack::new(Format::Kdl, platforms);
        let kind = match source {
            SourceKind::Hangar => ProjectKind::Plugin,
            _ => ProjectKind::Mod,
        };
        let found = pack.found(&context, source, kind, "").await;
        let downloads: Vec<u64> = found.iter().filter_map(|found| found.downloads).collect();

        assert!(downloads.len() > 10, "{source:?}: {found:?}");
        assert!(
            downloads.is_sorted_by(|more, fewer| more >= fewer),
            "{source:?}: {downloads:?}"
        );
    }
}

#[tokio::test]
async fn files_and_folders_from_the_pack() {
    for (source, text, title, built) in [
        (
            SourceKind::File,
            "files/options.txt",
            "options.txt",
            "options.txt",
        ),
        (SourceKind::Folder, "files/", "files", "options.txt"),
    ] {
        let pack = Pack::new(Format::Kdl, NEOFORGE);
        let context = pack.project.context().await;
        let found = pack.found(&context, source, ProjectKind::Mod, text).await;

        pack.add(&context, ProjectKind::Mod, addon_titled(&found, title))
            .await;
        pack.builds_to(&context, "", built).await;
    }
}

const SEARCH: &str =
    r#"{"data":[{"id":456,"name":"X Mod","slug":"x-mod","summary":"a mod","downloadCount":7}]}"#;

#[tokio::test]
async fn curseforge_against_a_stand_in() {
    let jar = "jar bytes";
    let sha1 = ChecksumAlgorithm::Sha1.digest(jar.as_bytes());
    let file = format!(
        r#"{{"id":123,"fileName":"x.jar","fileLength":9,"downloadUrl":"{{server}}/x.jar","releaseType":1,"fileDate":"2026-01-01T00:00:00Z","gameVersions":["1.21.1","NeoForge"],"hashes":[{{"algo":1,"value":"{sha1}"}}]}}"#
    );
    let listing: &'static str = Box::leak(format!(r#"{{"data":[{file}]}}"#).into_boxed_str());
    let single: &'static str = Box::leak(format!(r#"{{"data":{file}}}"#).into_boxed_str());
    let server = FakeServer::start([
        ("/mods/search", SEARCH),
        ("/mods/files", listing),
        ("/mods/456/files", listing),
        ("/mods/456/files/123", single),
        ("/x.jar", "jar bytes"),
    ]);

    for format in [Format::Kdl, Format::Packwiz] {
        let pack = Pack::new(format, NEOFORGE);
        let mut context = pack.project.context().await;
        context.api_urls.curseforge = server.url.clone();
        context.credentials.curseforge_api_key = Some("stand-in".to_owned());
        let found = pack
            .found(&context, SourceKind::CurseForge, ProjectKind::Mod, "x")
            .await;

        pack.add(&context, ProjectKind::Mod, addon_titled(&found, "X Mod"))
            .await;
        pack.builds_to(&context, "mods", "x.jar").await;
        if matches!(format, Format::Packwiz) {
            let written = std::fs::read_to_string(pack.root().join("mods/x-mod.pw.toml")).unwrap();
            assert!(written.contains("project-id = 456"), "{written}");
        }
    }
}

const SHARED_SLUG: &str = r#"{"data":[{"id":1,"name":"X Mod","slug":"x","classId":6},{"id":2,"name":"X Textures","slug":"x","classId":12}]}"#;

#[tokio::test]
async fn a_curseforge_slug_is_read_in_the_section_of_its_folder() {
    let sha1 = ChecksumAlgorithm::Sha1.digest(b"jar bytes");
    let leaked = |text: String| -> &'static str { Box::leak(text.into_boxed_str()) };
    let file = |id: u32, project: u32, name: &str| {
        format!(
            r#"{{"id":{id},"modId":{project},"fileName":"{name}","fileLength":9,"downloadUrl":"{{server}}/{name}","releaseType":1,"fileDate":"2026-01-01T00:00:00Z","gameVersions":["1.21.1","NeoForge"],"hashes":[{{"algo":1,"value":"{sha1}"}}]}}"#
        )
    };
    let (of_mod, of_textures) = (file(11, 1, "x.jar"), file(22, 2, "x.zip"));
    let textures = leaked(format!(r#"{{"data":[{of_textures}]}}"#));
    let server = FakeServer::start([
        ("/mods/search", SHARED_SLUG),
        ("/mods", SHARED_SLUG),
        ("/mods/files", textures),
        ("/mods/1/files", leaked(format!(r#"{{"data":[{of_mod}]}}"#))),
        ("/mods/2/files", textures),
        (
            "/mods/2/files/22",
            leaked(format!(r#"{{"data":{of_textures}}}"#)),
        ),
        ("/mods/1/description", r#"{"data":""}"#),
        ("/mods/2/description", r#"{"data":""}"#),
        ("/mods/1/files/11/changelog", r#"{"data":""}"#),
        ("/mods/2/files/22/changelog", r#"{"data":""}"#),
        ("/x.jar", "jar bytes"),
        ("/x.zip", "jar bytes"),
    ]);
    let pack = Pack::new(Format::Kdl, NEOFORGE);
    let mut context = pack.project.context().await;
    context.api_urls.curseforge = server.url.clone();
    context.credentials.curseforge_api_key = Some("stand-in".to_owned());
    let kind = ProjectKind::ResourcePack;
    let found = pack
        .found(&context, SourceKind::CurseForge, kind, "x")
        .await;

    pack.add(&context, kind, addon_titled(&found, "X Textures"))
        .await;
    pack.builds_to(&context, "resourcepacks", "x.zip").await;
    let request = PageRequest {
        kind,
        ..page_of(SourceKind::CurseForge, "x", "minecraft")
    };
    let page = project_page::load(&context, &request).await.unwrap();

    assert_eq!(page.title, "X Textures");
}

fn page_of(source: SourceKind, project: &str, loader: &str) -> PageRequest {
    PageRequest {
        source,
        project: project.to_owned(),
        kind: ProjectKind::Mod,
        loaders: vec![loader.to_owned()],
        minecraft: Some("1.21.1".to_owned()),
    }
}

#[tokio::test]
async fn a_curseforge_page_against_a_stand_in() {
    let files = r#"{"data":[{"id":123,"fileName":"x.jar","fileLength":9,"displayName":"X 1.0","releaseType":2,"fileDate":"2026-01-01T00:00:00Z","dependencies":[{"modId":789,"relationType":3}]}]}"#;
    let server = FakeServer::start([
        ("/mods/search", SEARCH),
        ("/mods/456/description", r#"{"data":"<p>About X</p>"}"#),
        ("/mods/456/files", files),
        (
            "/mods/456/files/123/changelog",
            r#"{"data":"<p>fixed</p>"}"#,
        ),
        (
            "/mods",
            r#"{"data":[{"id":789,"name":"Lib","slug":"lib"}]}"#,
        ),
    ]);
    let mut context = Pack::new(Format::Kdl, NEOFORGE).project.context().await;
    context.api_urls.curseforge = server.url.clone();
    context.credentials.curseforge_api_key = Some("stand-in".to_owned());

    let request = page_of(SourceKind::CurseForge, "x-mod", "neoforge");
    let page = project_page::load(&context, &request).await.unwrap();
    let release = &page.releases[0];

    assert_eq!((page.id.as_str(), page.title.as_str()), ("456", "X Mod"));
    assert_eq!(page.body, "<p>About X</p>");
    assert_eq!(release.dated.release.version_id, "123");
    assert_eq!(release.dated.release.version_number, "X 1.0");
    assert_eq!(release.dated.channel, ListedChannel::Beta);
    assert_eq!(release.changelog, "<p>fixed</p>");
    assert_eq!(release.dependencies[0].title, "Lib");
    assert_eq!(release.dependencies[0].need, Need::Required);
}

#[tokio::test]
#[ignore = "talks to the real services"]
async fn hangar_and_github_pages() {
    let context = Pack::new(Format::Kdl, "platform paper")
        .project
        .context()
        .await;

    for (source, project) in [
        (SourceKind::Hangar, "ViaVersion"),
        (SourceKind::GitHub, "EssentialsX/Essentials"),
    ] {
        let request = page_of(source, project, "paper");
        let page = project_page::load(&context, &request).await.unwrap();

        assert!(!page.body.is_empty() && !page.releases.is_empty());
        assert!(page.icon.is_some() && page.downloads.is_some());
    }
}
