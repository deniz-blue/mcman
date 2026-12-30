mod common;

use common::building::{build_all, build_all_with};
use mcman_io::{checksum::ChecksumAlgorithm, location::Location};
use mcman_ops::project::manifest_from_pack::ManifestFromPack;
use mcman_output::TaskHandle;
use mcman_resolve::{context::AppContext, reuse::LockfileReuse};
use mcman_test_support::{fake_server::FakeServer, scratch_project::ScratchProject};

const JAR: &str = "jar bytes";
const PROJECT: &str = r#"{"id":"PROJ","slug":"known","title":"Known","description":"","client_side":"optional","server_side":"required","game_versions":[],"loaders":[],"versions":[]}"#;
const CURSEFORGE_PROJECT: &str = r#"{"id":238222,"slug":"jei","name":"JEI","classId":6}"#;
const MODRINTH_FILE: &str = "https://cdn.modrinth.com/data/PROJ/versions/VERS/known-1.0.jar";
const SECOND_MODRINTH_FILE: &str =
    "https://cdn.modrinth.com/data/PROJ/versions/VERS/known-extra-1.0.jar";

fn metafile(server: &str, jar: &str, side: &str, rest: &str) -> String {
    let hash = ChecksumAlgorithm::Sha256.digest(JAR.as_bytes());

    format!(
        "name = \"{jar}\"\nfilename = \"{jar}-1.0.jar\"\nside = \"{side}\"\n\n[download]\nurl = \"{server}/{jar}-1.0.jar\"\nhash-format = \"sha256\"\nhash = \"{hash}\"\n{rest}"
    )
}

fn source_pack(project: &ScratchProject, server: &str) {
    let option = "\n[option]\noptional = true\ndescription = \"more of it\"\ndefault = true\n";
    let metafiles = [
        (
            "mods/tool-server.pw.toml",
            metafile(server, "tool", "server", ""),
        ),
        (
            "mods/tool-client.pw.toml",
            metafile(server, "tool", "client", ""),
        ),
        (
            "mods/extra.pw.toml",
            metafile(server, "addon", "both", option),
        ),
    ];

    let mut index = "hash-format = \"sha256\"\n".to_owned();
    for (path, text) in &metafiles {
        let hash = ChecksumAlgorithm::Sha256.digest(text.as_bytes());
        index.push_str(&format!(
            "\n[[files]]\nfile = \"{path}\"\nhash = \"{hash}\"\nmetafile = true\n"
        ));
        project.write(&format!("source/{path}"), text);
    }
    project.write("source/index.toml", &index);

    let hash = ChecksumAlgorithm::Sha256.digest(index.as_bytes());
    project.write(
        "source/pack.toml",
        &format!(
            "name = \"Source\"\npack-format = \"packwiz:1.1.0\"\n\n[index]\nfile = \"index.toml\"\nhash-format = \"sha256\"\nhash = \"{hash}\"\n\n[versions]\nminecraft = \"1.21.1\"\n"
        ),
    );
}

fn server() -> FakeServer {
    FakeServer::start([("/tool-1.0.jar", JAR), ("/addon-1.0.jar", JAR)])
}

fn assert_keeps_the_metafiles(project: &ScratchProject, out: &str) {
    for (name, side) in [("tool-server", "server"), ("tool-client", "client")] {
        let text = project.read(&format!("{out}/mods/{name}.pw.toml"));
        assert!(text.contains(&format!("side = \"{side}\"")), "{text}");
        assert!(!text.contains("[option]"), "{text}");
    }
    let extra = project.read(&format!("{out}/mods/extra.pw.toml"));
    for line in [
        "[option]",
        "optional = true",
        "description = \"more of it\"",
        "default = true",
    ] {
        assert!(extra.contains(line), "{line}: {extra}");
    }
}

#[tokio::test]
async fn an_included_pack_keeps_its_metafiles() {
    let server = server();
    let project = ScratchProject::new(
        r#"
platform minecraft version="1.21.1"
include packwiz "./source/pack.toml"
target "pack" path="./out" type="packwiz"
"#,
    );
    source_pack(&project, &server.url);

    build_all(&project, LockfileReuse::Prefer)
        .await
        .expect("the build");
    assert_keeps_the_metafiles(&project, "out");

    build_all(&project, LockfileReuse::Only)
        .await
        .expect("the names are read back from the lockfile");
}

#[tokio::test]
async fn a_project_made_from_a_pack_keeps_its_metafiles() {
    let server = server();
    let project = ScratchProject::new("");
    source_pack(&project, &server.url);

    let made = ManifestFromPack::read(
        &project.context().await,
        &Location::Path(project.path("mcman.kdl")),
        &Location::Path(project.path("source/pack.toml")),
        &TaskHandle::silent(),
    )
    .await
    .expect("the manifest");
    assert_eq!(
        mcman_kdl::format(&made.manifest).expect("KDL"),
        made.manifest
    );
    for declared in ["tool-server", "tool-client", "extra"] {
        let property = format!("meta:metafile={declared}");
        assert!(made.manifest.contains(&property), "{}", made.manifest);
    }
    project.write("mcman.kdl", &made.manifest);

    build_all(&project, LockfileReuse::Prefer)
        .await
        .expect("the build");
    assert_keeps_the_metafiles(&project, "out/pack");

    let lockfile = project.read("mcman.lock");
    assert!(lockfile.contains("meta:metafile=tool-client"), "{lockfile}");
    assert!(lockfile.contains("meta:optional=#true"), "{lockfile}");
}

#[tokio::test]
async fn a_project_of_its_own_locks_nothing_about_metafiles() {
    let server = server();
    let project = ScratchProject::new(&format!(
        r#"
platform minecraft version="1.21.1"
use download "{url}/tool-1.0.jar"
target "pack" path="./out" type="packwiz"
"#,
        url = server.url
    ));

    build_all(&project, LockfileReuse::Prefer)
        .await
        .expect("the build");

    let lockfile = project.read("mcman.lock");
    assert!(!lockfile.contains("meta:"), "{lockfile}");
}

fn leaked(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

fn sha(algorithm: ChecksumAlgorithm) -> String {
    algorithm.digest(JAR.as_bytes())
}

fn both_apis() -> FakeServer {
    let sha1 = sha(ChecksumAlgorithm::Sha1);
    let sha512 = sha(ChecksumAlgorithm::Sha512);
    let version = format!(
        r#"{{"id":"VERS","project_id":"PROJ","name":"1.0","version_number":"1.0","version_type":"release","date_published":"2026-01-01T00:00:00Z","game_versions":["1.21.1"],"loaders":["fabric"],"dependencies":[],"files":[{{"url":"{MODRINTH_FILE}","filename":"known-1.0.jar","primary":true,"size":9,"hashes":{{"sha1":"{sha1}","sha512":"{sha512}"}}}},{{"url":"{SECOND_MODRINTH_FILE}","filename":"known-extra-1.0.jar","primary":false,"size":9,"hashes":{{"sha1":"{sha1}","sha512":"{sha512}"}}}}]}}"#
    );
    let versions = leaked(format!("[{version}]"));
    let projects = leaked(format!("[{PROJECT}]"));
    let file = format!(
        r#"{{"id":111,"fileName":"jei.jar","fileLength":9,"downloadUrl":"{{server}}/jei.jar","hashes":[{{"value":"{sha1}","algo":1}}]}}"#
    );
    let found = leaked(format!(r#"{{"data":[{CURSEFORGE_PROJECT}]}}"#));

    FakeServer::start([
        ("/v2/versions", versions),
        ("/v2/version_files", "{}"),
        ("/v2/version/VERS", leaked(version)),
        ("/v2/projects", projects),
        ("/v2/project/known", PROJECT),
        ("/v2/project/known/version", versions),
        ("/mods", found),
        ("/mods/search", found),
        ("/mods/files", leaked(format!(r#"{{"data":[{file}]}}"#))),
        (
            "/mods/238222/files/111",
            leaked(format!(r#"{{"data":{file}}}"#)),
        ),
        ("/jei.jar", JAR),
        ("/tool-1.0.jar", JAR),
        ("/plain-1.0.jar", JAR),
    ])
}

fn listed_metafiles(server: &str) -> [(&'static str, String); 5] {
    let sha1 = sha(ChecksumAlgorithm::Sha1);
    let sha512 = sha(ChecksumAlgorithm::Sha512);
    let by_url = |name: &str, filename: &str, side: &str, url: &str, update: &str| {
        format!(
            "name = \"{name}\"\nfilename = \"{filename}\"\nside = \"{side}\"\n\n[download]\nurl = \"{url}\"\nhash-format = \"sha512\"\nhash = \"{sha512}\"\n{update}"
        )
    };

    [
        (
            "mods/the-tool.pw.toml",
            by_url(
                "The Tool",
                "tool-1.0.jar",
                "both",
                &format!("{server}/tool-1.0.jar"),
                "",
            ),
        ),
        (
            "mods/plain.pw.toml",
            by_url(
                "plain-1.0",
                "plain-1.0.jar",
                "both",
                &format!("{server}/plain-1.0.jar"),
                "",
            ),
        ),
        (
            "mods/known.pw.toml",
            by_url(
                "Known (as the pack calls it)",
                "known-1.0.jar",
                "client",
                MODRINTH_FILE,
                "\n[update.modrinth]\nmod-id = \"PROJ\"\nversion = \"VERS\"\n",
            ),
        ),
        (
            "mods/known-extra.pw.toml",
            by_url(
                "Known extra",
                "known-extra-1.0.jar",
                "both",
                SECOND_MODRINTH_FILE,
                "\n[update.modrinth]\nmod-id = \"PROJ\"\nversion = \"VERS\"\n",
            ),
        ),
        (
            "mods/jei.pw.toml",
            format!(
                "name = \"Just Enough Items\"\nfilename = \"jei.jar\"\nside = \"server\"\n\n[download]\nhash-format = \"sha1\"\nhash = \"{sha1}\"\nmode = \"metadata:curseforge\"\n\n[update.curseforge]\nfile-id = 111\nproject-id = 238222\n"
            ),
        ),
    ]
}

fn write_source_pack(project: &ScratchProject, metafiles: &[(&str, String)]) {
    let mut index = "hash-format = \"sha256\"\n".to_owned();
    for (path, text) in metafiles {
        let hash = ChecksumAlgorithm::Sha256.digest(text.as_bytes());
        index.push_str(&format!(
            "\n[[files]]\nfile = \"{path}\"\nhash = \"{hash}\"\nmetafile = true\n"
        ));
        project.write(&format!("source/{path}"), text);
    }
    project.write("source/index.toml", &index);

    let hash = ChecksumAlgorithm::Sha256.digest(index.as_bytes());
    project.write(
        "source/pack.toml",
        &format!(
            "name = \"Source\"\npack-format = \"packwiz:1.1.0\"\n\n[index]\nfile = \"index.toml\"\nhash-format = \"sha256\"\nhash = \"{hash}\"\n\n[versions]\nminecraft = \"1.21.1\"\nfabric = \"0.16.10\"\n"
        ),
    );
}

async fn context_for(project: &ScratchProject, server: &str) -> AppContext {
    let mut context = project.context().await;
    context.api_urls.modrinth = server.to_owned();
    context.api_urls.curseforge = server.to_owned();
    context.credentials.curseforge_api_key = Some("test-key".to_owned());
    context
}

fn assert_same_values(project: &ScratchProject, metafiles: &[(&str, String)], out: &str) {
    for (path, source) in metafiles {
        let written = project.read(&format!("{out}/{path}"));
        assert_eq!(
            written.parse::<toml::Table>().expect("toml"),
            source.parse::<toml::Table>().expect("toml"),
            "{path}"
        );
    }
}

#[tokio::test]
async fn an_included_pack_is_written_back_with_the_same_values() {
    let server = both_apis();
    let project = ScratchProject::new(
        r#"
platform minecraft version="1.21.1"
platform fabric loader="0.16.10"
include packwiz "./source/pack.toml"
target "pack" path="./out" type="packwiz"
"#,
    );
    let metafiles = listed_metafiles(&server.url);
    write_source_pack(&project, &metafiles);
    let context = context_for(&project, &server.url).await;

    build_all_with(&project, &context, LockfileReuse::Prefer)
        .await
        .expect("the build");
    assert_same_values(&project, &metafiles, "out");

    build_all_with(&project, &context, LockfileReuse::Only)
        .await
        .expect("everything is read back from the lockfile");
    assert_same_values(&project, &metafiles, "out");
}

#[tokio::test]
async fn a_project_made_from_a_pack_writes_the_same_values() {
    let server = both_apis();
    let project = ScratchProject::new("");
    let metafiles = listed_metafiles(&server.url);
    write_source_pack(&project, &metafiles);
    let context = context_for(&project, &server.url).await;

    let made = ManifestFromPack::read(
        &context,
        &Location::Path(project.path("mcman.kdl")),
        &Location::Path(project.path("source/pack.toml")),
        &TaskHandle::silent(),
    )
    .await
    .expect("the manifest");
    assert_eq!(
        mcman_kdl::format(&made.manifest).expect("KDL"),
        made.manifest
    );
    for written in [
        "meta:display-name=\"The Tool\"",
        "meta:display-name=\"Known (as the pack calls it)\"",
        "meta:display-name=\"Just Enough Items\"",
        "files=known-extra-1.0.jar",
    ] {
        assert!(made.manifest.contains(written), "{}", made.manifest);
    }
    assert!(
        !made.manifest.contains("meta:display-name=plain-1.0"),
        "{}",
        made.manifest
    );
    project.write("mcman.kdl", &made.manifest);

    build_all_with(&project, &context, LockfileReuse::Prefer)
        .await
        .expect("the build");
    assert_same_values(&project, &metafiles, "out/pack");

    let asked = server.requests();
    build_all_with(&project, &context, LockfileReuse::Only)
        .await
        .expect("everything is read back from the lockfile");
    assert_same_values(&project, &metafiles, "out/pack");
    assert_eq!(server.requests(), asked);
}

#[tokio::test]
async fn a_curseforge_mod_mcman_found_is_named_after_its_project() {
    let server = both_apis();
    let project = ScratchProject::new(
        r#"
platform minecraft version="1.21.1"
platform fabric loader="0.16.10"
dir mods {
    use curseforge jei version="111"
}
target "pack" path="./out" type="packwiz"
"#,
    );

    build_all_with(
        &project,
        &context_for(&project, &server.url).await,
        LockfileReuse::Prefer,
    )
    .await
    .expect("the build");

    let written = project.read("out/mods/jei.pw.toml");
    assert!(written.contains("name = \"JEI\""), "{written}");
    assert!(written.contains("[update.curseforge]"), "{written}");
}
