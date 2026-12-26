mod common;

use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};

use common::{fake_server::FakeServer, ScratchProject};
use mcman_edit::{Edit, EntryId};
use mcman_io::checksum::ChecksumAlgorithm;
use mcman_ops::{
    context::AppContext,
    convert::{convert, PackSource},
    editing::{left_behind_by_saving_as, open_pack, pack_at, save_as, OpenPack},
    project::Project,
};
use mcman_output::TaskReporter;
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
    convert(context, &source, to, &TaskReporter::open()).await?;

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
            match path.is_dir() {
                true => folders.push(path),
                false => entries.push(path),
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
    save_as(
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

#[tokio::test]
async fn an_old_server_toml_becomes_a_project() {
    let project = ScratchProject::new("");
    let server = fake_server();
    let context = context_for(&project, &server).await;
    project.write(
        "old/network.toml",
        "name = 'Net'\nport = 25577\n\n[servers.smp]\nport = 25566\ngroups = ['backend']\n\n\
         [variables]\nSECRET = 'nw'\n\n[[groups.backend.mods]]\ntype = 'mr'\nid = 'ferritecore'\n",
    );
    project.write(
        "old/smp/server.toml",
        "name = 'smp'\nmc_version = '1.21.1'\n\n[jar]\ntype = 'fabric'\nloader = '0.16.10'\n\n\
         [variables]\nMOTD = 'hello'\n\n[launcher]\nmemory = '4G'\n\n\
         [hooks.backup]\nwhen = 'prebuild'\nlinux = 'true'\n\n\
         [[mods]]\ntype = 'modrinth'\nid = 'lithium'\nversion = 'latest'\n\n\
         [[mods]]\ntype = 'url'\nurl = 'https://example.com/own.jar'\n\n\
         [[clientsidemods]]\ntype = 'modrinth'\nid = 'sodium'\nversion = 'abc'\noptional = true\ndesc = 'faster'\n\n\
         [[worlds.world.datapacks]]\ntype = 'modrinth'\nid = 'terralith'\n",
    );
    project.write(
        "old/smp/config/server.properties",
        "server-port=${SERVER_PORT}\nmotd=${MOTD} ${NW_SECRET}\nlevel-seed=${SEED}\nview=${VIEW:8}\n",
    );
    let source =
        PackSource::parse(&project.path("old/smp").display().to_string()).expect("a server folder");

    let converted = convert(
        &context,
        &source,
        &project.path("new/mcman.kdl"),
        &TaskReporter::open(),
    )
    .await
    .expect("converts");

    let manifest = project.read("new/mcman.kdl");
    for line in [
        "meta name=smp",
        "platform minecraft version=\"1.21.1\"",
        "platform fabric loader=\"0.16.10\"",
        "use fabric server meta:side=server",
        "use modrinth lithium",
        "use modrinth ferritecore",
        "use download \"https://example.com/own.jar\"",
        "use modrinth sodium version=abc meta:side=client meta:optional=#true meta:optional-description=faster",
        "dir \"world/datapacks\"",
        "use modrinth terralith",
        "use folder \"./files\" meta:overwrite=#true",
        "target server path=\"./server\" type=server",
    ] {
        assert!(manifest.contains(line), "no {line:?} in:\n{manifest}");
    }
    assert_eq!(
        project.read("new/files/server.properties"),
        "server-port=25566\nmotd=hello nw\nlevel-seed=${SEED}\nview=${VIEW:8}\n"
    );
    assert_eq!(
        converted.filled_in,
        ["server.properties: MOTD, NW_SECRET, SERVER_PORT"]
    );
    let listed = converted.not_carried.join("\n");
    for named in ["memory", "`backup`", "the network `Net`", "SEED, VIEW"] {
        assert!(listed.contains(named), "no {named:?} in:\n{listed}");
    }
    assert!(Project::load(project.path("new/mcman.kdl")).await.is_ok());
}

#[tokio::test]
async fn old_neoforge_and_forge_servers_keep_their_server() {
    for (kind, minecraft, loader) in [
        ("neoforge", "1.21.1", "21.1.9"),
        ("forge", "1.20.1", "47.4.0"),
    ] {
        let project = ScratchProject::new("");
        let server = fake_server();
        let context = context_for(&project, &server).await;
        project.write(
            "old/server.toml",
            &format!(
                "name = 'smp'\nmc_version = '{minecraft}'\n\n[jar]\ntype = '{kind}'\nloader = '{loader}'\n"
            ),
        );
        let source =
            PackSource::parse(&project.path("old").display().to_string()).expect("a server folder");

        let converted = convert(
            &context,
            &source,
            &project.path("new/mcman.kdl"),
            &TaskReporter::open(),
        )
        .await
        .expect("converts");

        let manifest = project.read("new/mcman.kdl");
        for line in [
            format!("platform {kind} loader=\"{loader}\""),
            format!("use {kind} server meta:side=server"),
        ] {
            assert!(manifest.contains(&line), "no {line:?} in:\n{manifest}");
        }
        assert_eq!(converted.not_carried, Vec::<String>::new());
    }
}

#[tokio::test]
async fn a_network_server_with_underscores_in_its_name_is_filled_in() {
    let project = ScratchProject::new("");
    let server = fake_server();
    let context = context_for(&project, &server).await;
    project.write(
        "old/network.toml",
        "name = 'Net'\nport = 25577\n\n[servers.sky_block]\nport = 25570\nip_address = '10.0.0.2'\n",
    );
    project.write(
        "old/sky_block/server.toml",
        "name = 'sky_block'\nmc_version = '1.21.1'\n\n[jar]\ntype = 'fabric'\nloader = '0.16.10'\n",
    );
    project.write(
        "old/sky_block/config/peers.txt",
        "${NW_SERVER_sky_block_IP}:${NW_SERVER_sky_block_PORT}\n",
    );
    let source = PackSource::parse(&project.path("old/sky_block").display().to_string())
        .expect("a server folder");

    convert(
        &context,
        &source,
        &project.path("new/mcman.kdl"),
        &TaskReporter::open(),
    )
    .await
    .expect("converts");

    assert_eq!(project.read("new/files/peers.txt"), "10.0.0.2:25570\n");
}
