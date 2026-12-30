use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};

use mcman_edit::{Edit, EntryId};
use mcman_editing::{
    open::{open_pack, OpenPack},
    save_as::{self, left_behind_by_saving_as},
};
use mcman_io::checksum::ChecksumAlgorithm;
use mcman_ops::{
    convert::{self, pack_file::pack_at, PackSource},
    project::targets,
};
use mcman_output::TaskReporter;
use mcman_resolve::{
    context::AppContext, project::Project, reuse::LockfileReuse, selection::TargetSelection,
};
use mcman_test_support::{fake_server::FakeServer, scratch_project::ScratchProject};
use serde_json::{json, Value};
use zip::{write::FileOptions, ZipArchive, ZipWriter};

const EVERYWHERE: &str = "a mod for both";
const SCREEN: &str = "a mod for players";

fn hash(algorithm: ChecksumAlgorithm, contents: &str) -> String {
    algorithm.digest(contents.as_bytes())
}

fn fake_server() -> FakeServer {
    FakeServer::start([
        ("/v2/version_files", "{}"),
        ("/everywhere.jar", EVERYWHERE),
        ("/screen.jar", SCREEN),
    ])
}

async fn context_for(project: &ScratchProject, server: &FakeServer) -> AppContext {
    let mut context = project.context().await;
    context.api_urls.modrinth = server.url.clone();

    context
}

async fn converted(context: &AppContext, from: &Path, to: &Path) -> miette::Result<()> {
    let source = PackSource::parse(&from.display().to_string())?;
    convert::pack(context, &source, to, &TaskReporter::open()).await?;

    Ok(())
}

fn write_packwiz(project: &ScratchProject, server: &str) {
    let metafile = |name: &str, side: &str, contents: &str| {
        let hash = hash(ChecksumAlgorithm::Sha512, contents);

        format!(
            "name = \"{name}\"\nfilename = \"{name}.jar\"\nside = \"{side}\"\n\n[download]\nurl = \"{server}/{name}.jar\"\nhash-format = \"sha512\"\nhash = \"{hash}\"\n"
        )
    };
    let files = [
        ("config/a.toml", "a = 1\n".to_owned(), false),
        (
            "mods/everywhere.pw.toml",
            metafile("everywhere", "both", EVERYWHERE),
            true,
        ),
        (
            "mods/screen.pw.toml",
            metafile("screen", "client", SCREEN),
            true,
        ),
    ];

    let mut index = "hash-format = \"sha256\"\n".to_owned();
    for (path, text, is_metafile) in &files {
        let hash = hash(ChecksumAlgorithm::Sha256, text);
        index.push_str(&format!(
            "\n[[files]]\nfile = \"{path}\"\nhash = \"{hash}\"\n"
        ));
        if *is_metafile {
            index.push_str("metafile = true\n");
        }
        project.write(&format!("source/{path}"), text);
    }
    project.write("source/index.toml", &index);
    let hash = hash(ChecksumAlgorithm::Sha256, &index);
    project.write(
        "source/pack.toml",
        &format!(
            "name = \"Source\"\nversion = \"1.0\"\npack-format = \"packwiz:1.1.0\"\n\n[index]\nfile = \"index.toml\"\nhash-format = \"sha256\"\nhash = \"{hash}\"\n\n[versions]\nminecraft = \"1.21.1\"\nfabric = \"0.16.10\"\n"
        ),
    );
}

fn mrpack_index(server: &str) -> String {
    let file = |name: &str, contents: &str, server_side: &str| {
        json!({
            "path": format!("mods/{name}.jar"),
            "downloads": [format!("{server}/{name}.jar")],
            "fileSize": contents.len(),
            "env": { "client": "required", "server": server_side },
            "hashes": {
                "sha1": hash(ChecksumAlgorithm::Sha1, contents),
                "sha512": hash(ChecksumAlgorithm::Sha512, contents),
            },
        })
    };

    json!({
        "formatVersion": 1, "game": "minecraft", "name": "Source", "versionId": "1.0",
        "dependencies": { "minecraft": "1.21.1", "fabric-loader": "0.16.10" },
        "files": [
            file("everywhere", EVERYWHERE, "required"),
            file("screen", SCREEN, "unsupported"),
        ],
    })
    .to_string()
}

fn write_zip(path: &Path, entries: &[(&str, String)]) {
    let mut zip = ZipWriter::new(File::create(path).expect("the archive"));
    for (name, contents) in entries {
        zip.start_file(*name, FileOptions::default())
            .expect("an entry");
        zip.write_all(contents.as_bytes()).expect("its contents");
    }
    zip.finish().expect("the zip");
}

fn names_in(path: &Path) -> Vec<String> {
    let mut zip = ZipArchive::new(File::open(path).expect("the archive")).expect("a zip");

    (0..zip.len())
        .map(|index| zip.by_index(index).expect("an entry").name().to_owned())
        .collect()
}

fn json_in(path: &Path, name: &str) -> Value {
    let mut zip = ZipArchive::new(File::open(path).expect("the archive")).expect("a zip");
    let mut text = String::new();
    zip.by_name(name)
        .expect("the entry")
        .read_to_string(&mut text)
        .expect("text");

    serde_json::from_str(&text).expect("JSON")
}

fn listed<'a>(index: &'a Value, path: &str) -> &'a Value {
    index["files"]
        .as_array()
        .expect("files")
        .iter()
        .find(|file| file["path"] == path)
        .unwrap_or_else(|| panic!("{path} is not in {index}"))
}

#[tokio::test]
async fn packwiz_becomes_an_mrpack() {
    let server = fake_server();
    let project = ScratchProject::new("");
    write_packwiz(&project, &server.url);
    let context = context_for(&project, &server).await;
    let output = project.path("out/source.mrpack");

    converted(&context, &project.path("source"), &output)
        .await
        .expect("converts");

    let index = json_in(&output, "modrinth.index.json");
    assert_eq!(index["name"], "Source");
    assert_eq!(index["versionId"], "1.0");
    assert_eq!(
        listed(&index, "mods/screen.jar")["env"]["server"],
        "unsupported"
    );
    assert_eq!(
        listed(&index, "mods/everywhere.jar")["hashes"]["sha512"],
        hash(ChecksumAlgorithm::Sha512, EVERYWHERE)
    );
    assert!(names_in(&output).contains(&"overrides/config/a.toml".to_owned()));
    assert!(!project.path("source/mcman.lock").exists());
    assert!(!project.path("out/mcman.lock").exists());
    assert!(!project.path("out/.mcman.state.json").exists());
}

#[tokio::test]
async fn packwiz_becomes_a_curseforge_pack_with_other_mods_inside() {
    let server = fake_server();
    let project = ScratchProject::new("");
    write_packwiz(&project, &server.url);
    let context = context_for(&project, &server).await;
    let output = project.path("source.zip");

    converted(&context, &project.path("source/pack.toml"), &output)
        .await
        .expect("converts");

    assert_eq!(json_in(&output, "manifest.json")["name"], "Source");
    let names = names_in(&output);
    for inside in [
        "overrides/mods/everywhere.jar",
        "overrides/mods/screen.jar",
        "overrides/config/a.toml",
    ] {
        assert!(names.contains(&inside.to_owned()), "{names:?}");
    }
}

#[tokio::test]
async fn packwiz_becomes_a_mcman_project() {
    let server = fake_server();
    let project = ScratchProject::new("");
    write_packwiz(&project, &server.url);
    let context = context_for(&project, &server).await;
    let output = project.path("new/mcman.kdl");

    converted(&context, &project.path("source"), &output)
        .await
        .expect("converts");

    let manifest = project.read("new/mcman.kdl");
    assert!(manifest.contains("meta name=Source"), "{manifest}");
    assert!(manifest.contains("./files/config"), "{manifest}");
    assert_eq!(project.read("new/files/config/a.toml"), "a = 1\n");
    assert_eq!(project.read("new/.gitignore"), ".mcman.state.json\n");
    assert!(!project.path("new/mcman.lock").exists());
}

#[tokio::test]
async fn an_mrpack_becomes_packwiz_and_packweave() {
    let server = fake_server();
    let project = ScratchProject::new("");
    let pack = project.path("source.mrpack");
    write_zip(
        &pack,
        &[
            ("modrinth.index.json", mrpack_index(&server.url)),
            ("overrides/config/a.toml", "a = 1\n".to_owned()),
        ],
    );
    let context = context_for(&project, &server).await;

    converted(&context, &pack, &project.path("wiz/pack.toml"))
        .await
        .expect("converts to packwiz");
    converted(&context, &pack, &project.path("weave/modpack.json"))
        .await
        .expect("converts to packweave");

    let screen = project.read("wiz/mods/screen.pw.toml");
    assert!(screen.contains("side = \"client\""), "{screen}");
    assert_eq!(project.read("wiz/config/a.toml"), "a = 1\n");
    let modpack: Value = serde_json::from_str(&project.read("weave/modpack.json")).expect("JSON");
    assert_eq!(modpack["name"], "Source");
    assert!(project.path("weave/index.json").is_file());
}

#[tokio::test]
async fn an_unpacked_mrpack_and_a_zipped_packweave_pack_are_read_too() {
    let server = fake_server();
    let project = ScratchProject::new("");
    project.write("unpacked/modrinth.index.json", &mrpack_index(&server.url));
    project.write("unpacked/overrides/config/a.toml", "a = 1\n");
    let context = context_for(&project, &server).await;

    converted(
        &context,
        &project.path("unpacked"),
        &project.path("weave/modpack.json"),
    )
    .await
    .expect("converts the folder");
    let mut entries = Vec::new();
    let mut folders = vec![project.path("weave")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).expect("a folder") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                folders.push(path);
            } else {
                entries.push(path);
            }
        }
    }
    let weave = project.path("weave");
    let entries: Vec<(String, String)> = entries
        .iter()
        .map(|path| {
            let name = path.strip_prefix(&weave).expect("inside").display();

            (
                name.to_string(),
                std::fs::read_to_string(path).expect("text"),
            )
        })
        .collect();
    let entries: Vec<(&str, String)> = entries
        .iter()
        .map(|(name, text)| (name.as_str(), text.clone()))
        .collect();
    write_zip(&project.path("zipped.zip"), &entries);

    let output = project.path("again.mrpack");
    converted(&context, &project.path("zipped.zip"), &output)
        .await
        .expect("converts the zipped pack");

    let index = json_in(&output, "modrinth.index.json");
    assert_eq!(
        listed(&index, "mods/screen.jar")["env"]["server"],
        "unsupported"
    );
}

#[tokio::test]
async fn a_project_is_converted_without_touching_it() {
    let server = fake_server();
    let manifest = format!(
        r#"
meta name="Own" version="2.0"
platform minecraft version="1.21.1"
platform fabric loader="0.16.10"
dir mods {{ use download "{}/everywhere.jar"; }}
target server path="./out" type=server
"#,
        server.url
    );
    let project = ScratchProject::new(&manifest);
    let context = context_for(&project, &server).await;
    let output = project.path("own.mrpack");

    converted(&context, &project.path(""), &output)
        .await
        .expect("converts");

    assert_eq!(json_in(&output, "modrinth.index.json")["name"], "Own");
    assert_eq!(project.read("mcman.kdl"), manifest);
    assert!(!project.path("mcman.lock").exists());
    assert!(!project.path("out").exists());
}

#[tokio::test]
async fn nothing_that_exists_is_written_over() {
    let server = fake_server();
    let project = ScratchProject::new("");
    write_packwiz(&project, &server.url);
    let context = context_for(&project, &server).await;
    project.write("taken.mrpack", "mine");
    project.write("wiz/pack.toml", "mine");

    for output in ["taken.mrpack", "wiz/pack.toml"] {
        let error = converted(&context, &project.path("source"), &project.path(output))
            .await
            .expect_err("it exists");

        assert!(error.to_string().contains("already exists"), "{error}");
        assert_eq!(project.read(output), "mine");
    }
}

#[tokio::test]
async fn a_name_that_says_no_format_is_refused() {
    let server = fake_server();
    let project = ScratchProject::new("");
    write_packwiz(&project, &server.url);
    let context = context_for(&project, &server).await;

    let error = converted(
        &context,
        &project.path("source"),
        &project.path("source.tar"),
    )
    .await
    .expect_err("unknown format");

    assert!(error.to_string().contains("x.mrpack"), "{error}");
    assert!(!project.path("source.tar").exists());
}

fn opened(path: &Path) -> OpenPack {
    open_pack(pack_at(path).expect("a pack")).expect("opens")
}

async fn saved_as(context: &AppContext, open: &OpenPack, output: &Path) -> miette::Result<()> {
    save_as::write(
        context,
        &open.file,
        open.document.as_ref(),
        output,
        &TaskReporter::silent(),
    )
    .await
}

fn without_the_screen_mod(open: &mut OpenPack) {
    open.document
        .apply(&Edit::Remove {
            id: EntryId("mods/screen.jar".to_owned()),
        })
        .expect("removes");
}

#[tokio::test]
async fn an_edited_pack_is_saved_as_a_new_file_and_the_old_one_stays() {
    let server = fake_server();
    let project = ScratchProject::new("");
    let pack = project.path("source.mrpack");
    write_zip(&pack, &[("modrinth.index.json", mrpack_index(&server.url))]);
    let context = context_for(&project, &server).await;
    let before = std::fs::read(&pack).expect("the pack");
    let mut open = opened(&pack);
    without_the_screen_mod(&mut open);

    saved_as(&context, &open, &project.path("copy.mrpack"))
        .await
        .expect("saves a copy");
    saved_as(&context, &open, &project.path("converted.zip"))
        .await
        .expect("saves another format");

    let copy = json_in(&project.path("copy.mrpack"), "modrinth.index.json");
    assert_eq!(copy["files"].as_array().expect("files").len(), 1);
    let converted = names_in(&project.path("converted.zip"));
    assert!(converted.contains(&"overrides/mods/everywhere.jar".to_owned()));
    assert!(!converted.contains(&"overrides/mods/screen.jar".to_owned()));
    assert_eq!(std::fs::read(&pack).expect("the pack"), before);
}

#[tokio::test]
async fn a_project_saved_elsewhere_takes_its_own_files_along() {
    let server = fake_server();
    let project = ScratchProject::new("");
    project.write(
        "old/mcman.kdl",
        "platform minecraft version=\"1.21.1\"\ndir config { use file \"./mine.toml\"; }\ndir other { use file \"../shared.toml\"; }\ntarget server type=server path=\"./out\"\n",
    );
    project.write("old/mine.toml", "mine = 1\n");
    project.write("shared.toml", "shared = 1\n");
    let context = context_for(&project, &server).await;
    let open = opened(&project.path("old/mcman.kdl"));
    let output = project.path("new/mcman.kdl");

    let left = left_behind_by_saving_as(&open.file, open.document.as_ref(), &output)
        .expect("a known format");
    saved_as(&context, &open, &output).await.expect("saves");

    assert_eq!(left, ["../shared.toml is outside the project"]);
    assert_eq!(project.read("new/mine.toml"), "mine = 1\n");
    assert_eq!(project.read("new/mcman.kdl"), project.read("old/mcman.kdl"));
}

#[tokio::test]
async fn a_project_saved_elsewhere_takes_the_files_of_its_packages_along() {
    let server = fake_server();
    let project = ScratchProject::new("");
    project.write(
        "old/mcman.kdl",
        "platform minecraft version=\"1.21.1\"\npackage settings { use folder \"./src\"; use file \"../shared.toml\"; }\n",
    );
    project.write("old/src/a.toml", "a = 1\n");
    project.write("shared.toml", "shared = 1\n");
    let context = context_for(&project, &server).await;
    let open = opened(&project.path("old/mcman.kdl"));
    let output = project.path("new/mcman.kdl");

    let left = left_behind_by_saving_as(&open.file, open.document.as_ref(), &output)
        .expect("a known format");
    saved_as(&context, &open, &output).await.expect("saves");

    assert_eq!(left, ["../shared.toml is outside the project"]);
    assert_eq!(project.read("new/src/a.toml"), "a = 1\n");
}

#[tokio::test]
async fn a_project_is_saved_under_another_name_beside_itself() {
    let server = fake_server();
    let project = ScratchProject::new("");
    let manifest =
        "platform minecraft version=\"1.21.1\"\ndir config { use file \"./mine.toml\"; }\n";
    project.write("mcman.kdl", manifest);
    project.write("mine.toml", "mine = 1\n");
    let context = context_for(&project, &server).await;
    let open = opened(&project.path("mcman.kdl"));

    saved_as(&context, &open, &project.path("second.kdl"))
        .await
        .expect("saves beside the old one");

    assert_eq!(project.read("second.kdl"), manifest);
    assert_eq!(project.read("mcman.kdl"), manifest);
}

#[tokio::test]
async fn what_a_curseforge_pack_cannot_say_is_listed_first() {
    let server = fake_server();
    let project = ScratchProject::new("");
    let pack = project.path("source.mrpack");
    write_zip(&pack, &[("modrinth.index.json", mrpack_index(&server.url))]);
    let open = opened(&pack);

    let left = left_behind_by_saving_as(&open.file, open.document.as_ref(), &project.path("a.zip"))
        .expect("a known format");

    for line in [
        "screen.jar is for the client only",
        "downloads that are not from CurseForge go in as files in overrides: 2",
    ] {
        assert!(left.contains(&line.to_owned()), "{left:?}");
    }
    assert!(!project.path("a.zip").exists());
}

async fn convert_old_server(project: &ScratchProject, server: &FakeServer) -> Vec<String> {
    let context = context_for(project, server).await;
    let source =
        PackSource::parse(&project.path("old/smp").display().to_string()).expect("a server folder");

    convert::pack(
        &context,
        &source,
        &project.path("new/mcman.kdl"),
        &TaskReporter::open(),
    )
    .await
    .expect("converts")
    .not_carried
}

fn assert_lines(manifest: &str, lines: &[&str]) {
    for line in lines {
        assert!(manifest.contains(line), "no {line:?} in:\n{manifest}");
    }
}

#[tokio::test]
async fn a_server_toml_repository_github_could_not_have_is_named_with_its_entry() {
    let project = ScratchProject::new("");
    let server = fake_server();
    project.write(
        "old/server.toml",
        "mc_version = '1.21.1'\n\n\
         [[mods]]\ntype = 'modrinth'\nid = 'lithium'\nversion = 'latest'\n\n\
         [[mods]]\ntype = 'ghrel'\nrepo = 'my org/tool'\ntag = 'latest'\nasset = 'tool.jar'\n",
    );
    let context = context_for(&project, &server).await;

    let refused = converted(
        &context,
        &project.path("old"),
        &project.path("new/mcman.kdl"),
    )
    .await
    .expect_err("refused");

    let causes: Vec<String> = refused.chain().map(ToString::to_string).collect();
    let message = causes.join(": ");
    for said in [
        "could not convert entry 2 of `[[mods]]` in server.toml",
        "`my org/tool` is not a GitHub repository",
    ] {
        assert!(message.contains(said), "no {said:?} in: {message}");
    }
}

#[tokio::test]
async fn an_old_server_toml_becomes_a_project() {
    let project = ScratchProject::new("");
    let server = fake_server();
    project.write("old/network.toml", "name = 'Net'\n");
    project.write(
        "old/smp/server.toml",
        "name = 'smp'\nmc_version = '1.21.1'\n\n[jar]\ntype = 'fabric'\nloader = '0.16.10'\n\n\
         [variables]\nMOTD = 'hello'\n\n[launcher]\nmemory = '4G'\n\n\
         [hooks.backup]\nwhen = 'prebuild'\n\n\
         [[mods]]\ntype = 'modrinth'\nid = 'lithium'\nversion = 'latest'\n\n\
         [[mods]]\ntype = 'url'\nurl = 'https://example.com/own.jar'\n\n\
         [[mods]]\ntype = 'cf'\nid = 'jei'\nversion = 'beta'\n\n\
         [[mods]]\ntype = 'ghrel'\nrepo = 'a/b'\ntag = 'latest'\nasset = 'b-${version}.jar'\n\n\
         [[mods]]\ntype = 'maven'\nurl = 'https://maven.example'\ngroup = 'g'\nartifact = 'odd'\nfilename = 'own-name'\n\n\
         [[clientsidemods]]\ntype = 'modrinth'\nid = 'sodium'\nversion = 'abc'\noptional = true\ndesc = 'faster'\n\n\
         [worlds.world]\ndownload = 'https://example.com/world.zip'\n\n\
         [[worlds.world.datapacks]]\ntype = 'modrinth'\nid = 'terralith'\n",
    );
    project.write("old/smp/config/server.properties", "motd=${MOTD}\n");

    let not_carried = convert_old_server(&project, &server).await;

    let manifest = project.read("new/mcman.kdl");
    assert_lines(
        &manifest,
        &[
            "meta name=smp",
            "platform minecraft version=\"1.21.1\"",
            "platform fabric loader=\"0.16.10\"",
            "use fabric server",
            "use modrinth lithium",
            "use download \"https://example.com/own.jar\"",
            "use curseforge jei channel=beta",
            "use github \"a/b\" asset=b-*.jar",
            "use modrinth sodium version=abc meta:optional=#true meta:optional-description=faster",
            "dir \"world/datapacks\"",
            "use modrinth terralith",
            "use folder \"../old/smp/config\" meta:overwrite=#true",
            "dir . meta:side=client",
            "dir . meta:side=server",
            "target server path=\"./server\" type=server",
        ],
    );
    assert_eq!(
        not_carried,
        [
            "hooks",
            "launcher",
            "variables",
            "mods.odd.filename",
            "worlds.world.download",
            "network.toml",
        ]
    );
    assert!(!project.path("new/files").exists());
    assert!(Project::load(project.path("new/mcman.kdl")).await.is_ok());
}

#[tokio::test]
async fn the_old_config_folder_is_built_from_where_it_is() {
    let project = ScratchProject::new("");
    let server = fake_server();
    project.write(
        "old/smp/server.toml",
        &format!(
            "mc_version = '1.21.1'\n\n[jar]\ntype = 'url'\nurl = '{}/everywhere.jar'\n",
            server.url
        ),
    );
    project.write("old/smp/config/server.properties", "motd=${MOTD}\n");
    convert_old_server(&project, &server).await;

    let context = context_for(&project, &server).await;
    let loaded = Project::load(project.path("new/mcman.kdl"))
        .await
        .expect("loads");
    targets::build(
        &context,
        &loaded,
        &TargetSelection::All,
        &LockfileReuse::Prefer,
        &TaskReporter::open(),
    )
    .await
    .expect("builds");

    assert_eq!(
        project.read("new/server/server.properties"),
        "motd=${MOTD}\n"
    );
    assert_eq!(project.read("new/server/everywhere.jar"), EVERYWHERE);
}

#[tokio::test]
async fn old_server_software_maps_without_asking_anybody() {
    for (jar, minecraft, lines) in [
        (
            "type = 'neoforge'\nloader = '21.1.9'",
            "1.21.1",
            ["platform neoforge loader=\"21.1.9\"", "use neoforge server"],
        ),
        (
            "type = 'forge'\nloader = '47.4.0'",
            "1.20.1",
            ["platform forge loader=\"47.4.0\"", "use forge server"],
        ),
        (
            "type = 'purpur'",
            "1.21.1",
            [
                "platform purpur",
                "use download \"https://api.purpurmc.org/v2/purpur/1.21.1/latest/download\"",
            ],
        ),
        (
            "type = 'velocity'",
            "latest",
            ["platform velocity", "use papermc velocity"],
        ),
    ] {
        let project = ScratchProject::new("");
        let server = fake_server();
        project.write(
            "old/smp/server.toml",
            &format!("mc_version = '{minecraft}'\n\n[jar]\n{jar}\n"),
        );

        let not_carried = convert_old_server(&project, &server).await;

        assert_lines(&project.read("new/mcman.kdl"), &lines);
        assert_eq!(not_carried, Vec::<String>::new());
    }
}

#[tokio::test]
async fn a_jar_that_cannot_be_read_is_told_apart_by_what_is_wrong() {
    for (jar, said) in [
        ("type = 'fabrik'", "unknown variant `fabrik`"),
        ("type = 'papermc'", "missing field `project`"),
    ] {
        let project = ScratchProject::new("");
        let server = fake_server();
        let context = context_for(&project, &server).await;
        project.write(
            "old/smp/server.toml",
            &format!("mc_version = '1.21.1'\n\n[jar]\n{jar}\n"),
        );

        let refused = converted(
            &context,
            &project.path("old/smp"),
            &project.path("new/mcman.kdl"),
        )
        .await
        .expect_err("refused");

        let causes: Vec<String> = refused.chain().map(ToString::to_string).collect();
        let message = causes.join(": ");
        assert!(message.contains(said), "no {said:?} in: {message}");
    }
}
