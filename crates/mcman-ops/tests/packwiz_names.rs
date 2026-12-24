mod common;

use common::{fake_server::FakeServer, ScratchProject};
use mcman_io::{checksum::ChecksumAlgorithm, location::Location};
use mcman_ops::{project::manifest_from_pack, resolve::LockfileReuse};
use mcman_output::TaskHandle;

const JAR: &str = "jar bytes";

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

    project
        .build(LockfileReuse::Prefer)
        .await
        .expect("the build");
    assert_keeps_the_metafiles(&project, "out");

    project
        .build(LockfileReuse::Only)
        .await
        .expect("the names are read back from the lockfile");
}

#[tokio::test]
async fn a_project_made_from_a_pack_keeps_its_metafiles() {
    let server = server();
    let project = ScratchProject::new("");
    source_pack(&project, &server.url);

    let made = manifest_from_pack(
        &project.context().await,
        &Location::Path(project.path("mcman.kdl")),
        &Location::Path(project.path("source/pack.toml")),
        &TaskHandle::silent(),
    )
    .await
    .expect("the manifest");
    for declared in ["tool-server", "tool-client", "extra"] {
        let property = format!("meta:metafile={declared}");
        assert!(made.manifest.contains(&property), "{}", made.manifest);
    }
    project.write("mcman.kdl", &made.manifest);

    project
        .build(LockfileReuse::Prefer)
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

    project
        .build(LockfileReuse::Prefer)
        .await
        .expect("the build");

    let lockfile = project.read("mcman.lock");
    assert!(!lockfile.contains("meta:"), "{lockfile}");
}
