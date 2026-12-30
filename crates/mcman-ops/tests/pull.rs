mod common;

use common::building::build_all_with;
use std::{
    collections::BTreeMap,
    io::{Cursor, Write},
    path::Path,
};

use mcman_io::checksum::ChecksumAlgorithm;
use mcman_ops::pull::{
    apply::apply_changes, cache::ChangeCache, change::Change, find_changes, BuiltFolder,
    FolderChanges,
};
use mcman_output::TaskReporter;
use mcman_resolve::{context::AppContext, project::Project, reuse::LockfileReuse};
use mcman_test_support::{fake_server::FakeServer, scratch_project::ScratchProject};
use zip::{write::FileOptions, ZipWriter};

const HEADER: &str = r#"platform minecraft version="1.21.1"
platform neoforge loader="21.1.1"
"#;

fn jar(mod_id: &str, version: &str) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let metadata = format!("[[mods]]\nmodId = \"{mod_id}\"\nversion = \"{version}\"\n");
    zip.start_file(
        "META-INF/neoforge.mods.toml",
        FileOptions::default().last_modified_time(zip::DateTime::default()),
    )
    .expect("a file in the jar");
    zip.write_all(metadata.as_bytes())
        .expect("writes the metadata");

    zip.finish().expect("a jar").into_inner()
}

fn put(project: &ScratchProject, relative: &str, contents: &[u8]) {
    let path = project.path(relative);
    std::fs::create_dir_all(path.parent().unwrap_or(Path::new("."))).expect("a directory");
    std::fs::write(path, contents).expect("writes the file");
}

fn delete(project: &ScratchProject, relative: &str) {
    std::fs::remove_file(project.path(relative)).expect("removes the file");
}

fn version(project: &str, id: &str, number: &str, file: &str, contents: &str) -> String {
    let sha1 = ChecksumAlgorithm::Sha1.digest(contents.as_bytes());
    let sha512 = ChecksumAlgorithm::Sha512.digest(contents.as_bytes());
    let size = contents.len();

    format!(
        r#"{{"id":"{id}","project_id":"{project}-id","name":"{number}","version_number":"{number}",
        "version_type":"release","date_published":"2026-01-01T00:00:00Z","game_versions":["1.21.1"],
        "loaders":["neoforge"],"dependencies":[],"files":[{{"url":"{{server}}/files/{file}",
        "filename":"{file}","primary":true,"size":{size},"hashes":{{"sha1":"{sha1}","sha512":"{sha512}"}}}}]}}"#
    )
}

fn modrinth_project(slug: &str) -> String {
    format!(
        r#"{{"id":"{slug}-id","slug":"{slug}","title":"{slug}","description":"","client_side":"required",
        "server_side":"required","game_versions":["1.21.1"],"loaders":["neoforge"],"versions":[]}}"#
    )
}

fn leaked(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

fn version_for_another_loader() -> String {
    let file = |name: &str, contents: &str, is_primary: bool| {
        let sha1 = ChecksumAlgorithm::Sha1.digest(contents.as_bytes());
        let sha512 = ChecksumAlgorithm::Sha512.digest(contents.as_bytes());
        let size = contents.len();

        format!(
            r#"{{"url":"{{server}}/files/{name}","filename":"{name}","primary":{is_primary},
            "size":{size},"hashes":{{"sha1":"{sha1}","sha512":"{sha512}"}}}}"#
        )
    };
    let main = file("odd.jar", "odd main", true);
    let extra = file("odd-extra.jar", "odd extra", false);

    format!(
        r#"{{"id":"DDDDDDDD","project_id":"odd-mod-id","name":"4.0.0","version_number":"4.0.0",
        "version_type":"release","date_published":"2026-01-01T00:00:00Z","game_versions":["1.21.1"],
        "loaders":["fabric"],"dependencies":[],"files":[{main},{extra}]}}"#
    )
}

fn client_only_project(slug: &str) -> String {
    modrinth_project(slug).replace(
        r#""server_side":"required""#,
        r#""server_side":"unsupported""#,
    )
}

/// Knows `cool-mod` in two versions, `other-mod` in one, and `odd-mod`, a client mod for Fabric
/// with a second file.
fn modrinth() -> FakeServer {
    let first = version("cool-mod", "AAAAAAAA", "1.0.0", "cool-1.jar", "cool one");
    let second = version("cool-mod", "BBBBBBBB", "2.0.0", "cool-2.jar", "cool two");
    let other = version("other-mod", "CCCCCCCC", "3.0.0", "other.jar", "other mod");
    let odd = version_for_another_loader();
    let by_hash: Vec<String> = [
        ("cool one", &first),
        ("cool two", &second),
        ("other mod", &other),
        ("odd extra", &odd),
    ]
    .iter()
    .map(|(contents, version)| {
        let sha1 = ChecksumAlgorithm::Sha1.digest(contents.as_bytes());
        format!(r#""{sha1}":{version}"#)
    })
    .collect();

    FakeServer::start([
        (
            "/v2/versions",
            leaked(format!("[{first},{second},{other},{odd}]")),
        ),
        (
            "/v2/version_files",
            leaked(format!("{{{}}}", by_hash.join(","))),
        ),
        (
            "/v2/projects",
            leaked(format!(
                "[{},{},{}]",
                modrinth_project("cool-mod"),
                modrinth_project("other-mod"),
                client_only_project("odd-mod")
            )),
        ),
        (
            "/v2/project/cool-mod/version",
            leaked(format!("[{second},{first}]")),
        ),
        (
            "/v2/project/other-mod/version",
            leaked(format!("[{other}]")),
        ),
        ("/files/cool-1.jar", "cool one"),
        ("/files/cool-2.jar", "cool two"),
        ("/v2/project/odd-mod/version", leaked(format!("[{odd}]"))),
        ("/files/other.jar", "other mod"),
        ("/files/odd.jar", "odd main"),
        ("/files/odd-extra.jar", "odd extra"),
    ])
}

struct Pack {
    project: ScratchProject,
    server: FakeServer,
}

impl Pack {
    fn new(manifest: &str) -> Self {
        Self {
            project: ScratchProject::new(&format!("{HEADER}{manifest}")),
            server: modrinth(),
        }
    }

    async fn context(&self) -> AppContext {
        let mut context = self.project.context().await;
        context.api_urls.modrinth = self.server.url.clone();

        context
    }

    async fn build(&self) {
        build_all_with(&self.project, &self.context().await, LockfileReuse::Prefer)
            .await
            .expect("the pack builds");
    }

    async fn loaded(&self) -> Project {
        Project::load(self.project.path("mcman.kdl"))
            .await
            .expect("the manifest loads")
    }

    async fn changes(&self) -> FolderChanges {
        let project = self.loaded().await;
        let built = BuiltFolder::of_target(&project, "client")
            .await
            .expect("the client was built");

        find_changes(
            &self.context().await,
            &project,
            &built,
            &ChangeCache::default(),
            &TaskReporter::open(),
        )
        .await
        .expect("the changes are listed")
    }

    async fn take(&self, found: &FolderChanges, taken: &[Change]) {
        let project = self.loaded().await;
        apply_changes(&self.context().await, &project, found, taken)
            .await
            .expect("the changes are taken");
    }

    async fn take_all(&self) -> Vec<String> {
        let found = self.changes().await;
        let all: Vec<Change> = found
            .changes
            .iter()
            .filter(|change| change.is_taken_with_all())
            .cloned()
            .collect();
        self.take(&found, &all).await;

        lines(&all)
    }

    fn folder(&self) -> BTreeMap<String, Vec<u8>> {
        let root = self.project.path("build/client");
        let mut files = BTreeMap::new();
        let mut pending = vec![root.clone()];

        while let Some(folder) = pending.pop() {
            for entry in std::fs::read_dir(folder).expect("a folder") {
                let path = entry.expect("an entry").path();
                if path.is_dir() {
                    pending.push(path);
                    continue;
                }
                let name = path
                    .strip_prefix(&root)
                    .expect("inside")
                    .display()
                    .to_string();
                files.insert(name, std::fs::read(&path).expect("reads"));
            }
        }

        files
    }

    async fn assert_building_changes_nothing(&self) {
        let before = self.folder();
        self.build().await;

        assert_eq!(
            self.folder().keys().collect::<Vec<_>>(),
            before.keys().collect::<Vec<_>>()
        );
        assert!(self.folder() == before, "building changed a file");
    }
}

fn lines(changes: &[Change]) -> Vec<String> {
    changes
        .iter()
        .map(|change| {
            let picked = if change.is_picked_by_default {
                "+"
            } else {
                "-"
            };

            format!("{picked} {} {change}", change.event)
        })
        .collect()
}

const CLIENT: &str = r#"
target client path="build/client" type=client
"#;

fn change_the_build_by_hand(project: &ScratchProject) {
    delete(project, "build/client/mods/gone.jar");
    std::fs::rename(
        project.path("build/client/mods/off.jar"),
        project.path("build/client/mods/off.jar.disabled"),
    )
    .expect("disables");
    project.write("build/client/config/a.toml", "a=2\n");
    project.write("build/client/mods/other.jar", "other mod");
    put(
        project,
        "build/client/mods/homemade.jar",
        &jar("homemade", "1"),
    );
    project.write("build/client/config/made/x.toml", "x");
    project.write("build/client/config/made/y.toml", "y");
    project.write("build/client/saves/world/level.dat", "");
    project.write("build/client/logs/latest.log", "");
}

#[tokio::test]
async fn taking_everything_leaves_a_build_with_nothing_to_do() {
    let pack = Pack::new(&format!(
        r#"
dir mods {{
    use file "jars/own.jar" // mine
    use file "jars/gone.jar"
    use file "jars/off.jar"
}}
dir "." {{
    use folder "files"
}}
{CLIENT}"#
    ));
    put(&pack.project, "jars/own.jar", &jar("own", "1"));
    put(&pack.project, "jars/gone.jar", &jar("gone", "1"));
    put(&pack.project, "jars/off.jar", &jar("off", "1"));
    pack.project.write("files/config/a.toml", "a=1\n");
    pack.build().await;

    change_the_build_by_hand(&pack.project);

    let found = pack.changes().await;
    assert_eq!(
        lines(&found.changes),
        [
            "+ new mods/homemade.jar: copy to files/mods/homemade.jar",
            "+ new mods/other.jar: add `use modrinth other-mod version=CCCCCCCC`",
            "+ removed mods/gone.jar: remove gone.jar",
            "+ disabled mods/off.jar: remove off.jar",
            "+ changed config/a.toml: copy to files/config/a.toml",
            "- new config/ (2 files): copy to files/config/made",
        ]
    );

    pack.take_all().await;

    let manifest = pack.project.read("mcman.kdl");
    assert!(
        manifest.contains("use file \"jars/own.jar\" // mine"),
        "{manifest}"
    );
    assert!(
        manifest.contains("use modrinth other-mod version=CCCCCCCC"),
        "{manifest}"
    );
    assert!(
        !manifest.contains("gone.jar") && !manifest.contains("off.jar"),
        "{manifest}"
    );
    assert_eq!(pack.project.read("files/config/a.toml"), "a=2\n");
    assert_eq!(pack.project.read("files/config/made/x.toml"), "x");
    pack.assert_building_changes_nothing().await;
    assert_eq!(lines(&pack.changes().await.changes), Vec::<String>::new());
}

#[tokio::test]
async fn the_listed_use_line_is_the_one_that_gets_written() {
    let pack = Pack::new(&format!(
        "dir mods meta:side=client {{\n    use file \"jars/own.jar\"\n}}\n{CLIENT}"
    ));
    put(&pack.project, "jars/own.jar", &jar("own", "1"));
    pack.build().await;
    pack.project
        .write("build/client/mods/odd-extra.jar", "odd extra");

    let taken = pack.take_all().await;

    let listed = taken[0].split('`').nth(1).expect("a quoted line");
    assert_eq!(
        listed,
        "use modrinth odd-mod version=DDDDDDDD loader=fabric files=odd-extra.jar"
    );
    let manifest = pack.project.read("mcman.kdl");
    assert!(
        manifest.lines().any(|line| line.trim() == listed),
        "{manifest}"
    );
    pack.assert_building_changes_nothing().await;
}

#[tokio::test]
async fn a_new_version_of_a_modrinth_mod_updates_its_line() {
    let pack = Pack::new(&format!(
        "dir mods {{\n    use modrinth cool-mod version=AAAAAAAA\n}}\n{CLIENT}"
    ));
    pack.build().await;
    delete(&pack.project, "build/client/mods/cool-1.jar");
    pack.project
        .write("build/client/mods/cool-2.jar", "cool two");

    let taken = pack.take_all().await;

    assert_eq!(
        taken,
        ["+ new version mods/cool-2.jar: update cool-mod to 2.0.0"]
    );
    let manifest = pack.project.read("mcman.kdl");
    assert!(
        manifest.contains("use modrinth cool-mod version=BBBBBBBB"),
        "{manifest}"
    );
    pack.assert_building_changes_nothing().await;
    assert!(pack.changes().await.changes.is_empty());
}

#[tokio::test]
async fn a_jar_of_a_mod_the_pack_has_replaces_its_line() {
    let pack = Pack::new(&format!(
        "dir mods {{\n    use file \"jars/lib-1.jar\" meta:overwrite=#true\n}}\n{CLIENT}"
    ));
    put(&pack.project, "jars/lib-1.jar", &jar("lib", "1"));
    pack.build().await;
    delete(&pack.project, "build/client/mods/lib-1.jar");
    put(
        &pack.project,
        "build/client/mods/lib-2.jar",
        &jar("lib", "2"),
    );

    let taken = pack.take_all().await;

    assert_eq!(
        taken,
        ["+ new version mods/lib-2.jar: replace lib-1.jar with `use file \"./jars/lib-2.jar\"`"]
    );
    let manifest = pack.project.read("mcman.kdl");
    assert!(
        manifest.contains("use file \"./jars/lib-2.jar\" meta:overwrite=#true"),
        "{manifest}"
    );
    assert!(!manifest.contains("lib-1"), "{manifest}");
    pack.assert_building_changes_nothing().await;
}

#[tokio::test]
async fn a_deleted_mod_the_pack_has_updated_since_is_still_listed_as_removed() {
    let pack = Pack::new(&format!(
        "dir mods {{\n    use modrinth cool-mod version=AAAAAAAA\n    use file \"jars/lib-1.jar\"\n    use file \"jars/stays.jar\"\n}}\n{CLIENT}"
    ));
    put(&pack.project, "jars/lib-1.jar", &jar("lib", "1"));
    put(&pack.project, "jars/stays.jar", &jar("stays", "1"));
    pack.build().await;
    delete(&pack.project, "build/client/mods/cool-1.jar");
    std::fs::rename(
        pack.project.path("build/client/mods/lib-1.jar"),
        pack.project.path("build/client/mods/lib-1.jar.disabled"),
    )
    .expect("disables");
    put(&pack.project, "jars/lib-2.jar", &jar("lib", "2"));
    let updated = pack
        .project
        .read("mcman.kdl")
        .replace("AAAAAAAA", "BBBBBBBB")
        .replace("lib-1", "lib-2");
    pack.project.write("mcman.kdl", &updated);

    let found = pack.changes().await;

    assert_eq!(
        lines(&found.changes),
        [
            "- removed mods/cool-1.jar: remove cool-mod (conflict, the project changed it since the last build)",
            "- disabled mods/lib-1.jar: remove lib-2.jar (conflict, the project changed it since the last build)",
        ]
    );

    pack.take(&found, &found.changes).await;

    let manifest = pack.project.read("mcman.kdl");
    assert!(
        !manifest.contains("cool-mod") && !manifest.contains("lib-"),
        "{manifest}"
    );
    assert!(pack.changes().await.changes.is_empty());
}

#[tokio::test]
async fn what_others_use_and_what_the_project_changed_too_are_not_picked() {
    let pack = Pack::new(&format!(
        r#"
dir mods {{
    use file "jars/shared.jar"
}}
dir "." {{
    use folder "files"
}}
{CLIENT}target server path="build/server" type=server
"#
    ));
    put(&pack.project, "jars/shared.jar", &jar("shared", "1"));
    pack.project.write("files/a.toml", "a=1\n");
    pack.build().await;
    delete(&pack.project, "build/client/mods/shared.jar");
    pack.project
        .write("build/client/a.toml", "a=from the game\n");
    pack.project.write("files/a.toml", "a=from the project\n");

    let found = pack.changes().await;

    assert_eq!(
        lines(&found.changes),
        [
            "- removed mods/shared.jar: remove shared.jar (also used by server)",
            "- changed a.toml: copy to files/a.toml (conflict, the project changed it since the last build; also used by server)",
        ]
    );
    assert!(found
        .changes
        .iter()
        .all(|change| !change.is_taken_with_all()));

    let named = found
        .named(&["mods/shared.jar".to_owned()])
        .expect("it is listed");
    pack.take(&found, &named).await;
    assert!(!pack.project.read("mcman.kdl").contains("shared.jar"));
    assert_eq!(pack.project.read("files/a.toml"), "a=from the project\n");
}

#[tokio::test]
async fn a_removed_mod_that_only_packs_share_is_picked() {
    let pack = Pack::new(&format!(
        r#"
meta version="1.0.0"
dir mods {{
    use file "jars/gone.jar"
}}
{CLIENT}
target packwiz path="build/packwiz" type=packwiz
target mrpack path="build/mrpack" type=mrpack
"#
    ));
    put(&pack.project, "jars/gone.jar", &jar("gone", "1"));
    pack.build().await;
    delete(&pack.project, "build/client/mods/gone.jar");

    assert_eq!(
        pack.take_all().await,
        ["+ removed mods/gone.jar: remove gone.jar (also used by packwiz, mrpack)"]
    );
    assert!(!pack.project.read("mcman.kdl").contains("gone.jar"));
    pack.assert_building_changes_nothing().await;
}

#[tokio::test]
async fn naming_one_file_of_a_folder_takes_only_that_one() {
    let pack = Pack::new(&format!("dir mods {{\n}}\n{CLIENT}"));
    pack.build().await;
    pack.project.write("build/client/config/made/x.toml", "x");
    pack.project.write("build/client/config/made/y.toml", "y");

    let found = pack.changes().await;
    assert_eq!(
        lines(&found.changes),
        ["- new config/ (2 files): copy to client-files/config, add `use folder \"./client-files/config\"`"]
    );
    let named = found
        .named(&["config/made/x.toml".to_owned()])
        .expect("it is in the folder");
    pack.take(&found, &named).await;

    let manifest = pack.project.read("mcman.kdl");
    assert!(
        manifest.contains("use file \"./client-files/config/made/x.toml\""),
        "{manifest}"
    );
    assert!(!pack
        .project
        .path("client-files/config/made/y.toml")
        .exists());
    pack.assert_building_changes_nothing().await;
    assert_eq!(
        lines(&pack.changes().await.changes),
        ["- new config/made/y.toml: copy to client-files/config/made/y.toml, add `use file \"./client-files/config/made/y.toml\"`"]
    );
}

#[tokio::test]
async fn a_whole_new_folder_becomes_one_line() {
    let pack = Pack::new(CLIENT);
    pack.build().await;
    pack.project.write("build/client/config/made/x.toml", "x");
    pack.project.write("build/client/config/y.toml", "y");

    pack.take_all().await;

    let manifest = pack.project.read("mcman.kdl");
    assert!(manifest.contains("dir config {"), "{manifest}");
    assert!(
        manifest.contains("use folder \"./client-files/config\""),
        "{manifest}"
    );
    pack.assert_building_changes_nothing().await;
    assert!(pack.changes().await.changes.is_empty());
}

#[tokio::test]
async fn an_entry_goes_into_the_dir_of_the_targets_own_group() {
    let pack = Pack::new(
        r#"
group {
    dir mods {
        use file "jars/server-only.jar"
    }
    target server path="build/server" type=server
}
group {
    dir mods {
        use file "jars/own.jar"
    }
    target client path="build/client" type=client
}
"#,
    );
    put(&pack.project, "jars/server-only.jar", &jar("there", "1"));
    put(&pack.project, "jars/own.jar", &jar("own", "1"));
    pack.build().await;
    pack.project
        .write("build/client/mods/other.jar", "other mod");

    let taken = pack.take_all().await;

    assert_eq!(
        taken,
        ["+ new mods/other.jar: add `use modrinth other-mod version=CCCCCCCC`"]
    );
    let manifest = pack.project.read("mcman.kdl");
    let own_group = manifest.find("jars/own.jar").expect("still there");
    let added = manifest.find("other-mod").expect("was added");
    assert!(added > own_group, "{manifest}");
    pack.assert_building_changes_nothing().await;
}

#[tokio::test]
async fn a_changed_file_of_an_included_pack_is_covered_by_a_use_of_its_own() {
    let pack = Pack::new(&format!("include packwiz \"theirs/pack.toml\"\n{CLIENT}"));
    let config = "theirs=1\n";
    let sha256 = |text: &str| ChecksumAlgorithm::Sha256.digest(text.as_bytes());
    let index = format!(
        "hash-format = \"sha256\"\n\n[[files]]\nfile = \"config/theirs.toml\"\nhash = \"{}\"\n",
        sha256(config)
    );
    pack.project.write("theirs/config/theirs.toml", config);
    pack.project.write("theirs/index.toml", &index);
    pack.project.write(
        "theirs/pack.toml",
        &format!(
            "name = \"theirs\"\npack-format = \"packwiz:1.1.0\"\n\n[index]\nfile = \"index.toml\"\nhash-format = \"sha256\"\nhash = \"{}\"\n\n[versions]\nminecraft = \"1.21.1\"\nneoforge = \"21.1.1\"\n",
            sha256(&index)
        ),
    );
    pack.build().await;
    pack.project
        .write("build/client/config/theirs.toml", "theirs=mine\n");

    let found = pack.changes().await;
    assert_eq!(
        lines(&found.changes),
        ["- changed config/theirs.toml: copy to client-files/config/theirs.toml, add `use file \"./client-files/config/theirs.toml\"`"]
    );
    let named = found
        .named(&["config/theirs.toml".to_owned()])
        .expect("it is listed");
    pack.take(&found, &named).await;

    pack.assert_building_changes_nothing().await;
    assert_eq!(pack.project.read("theirs/config/theirs.toml"), "theirs=1\n");
    assert!(pack.changes().await.changes.is_empty());
}

#[tokio::test]
async fn the_folder_of_an_included_packweave_pack_is_not_listed_as_new() {
    let pack = Pack::new(
        "include packweave \"theirs/modpack.json\"\ntarget client path=\".\" type=client\n",
    );
    let config = "theirs=1\n";
    let sha1 = ChecksumAlgorithm::Sha1.digest(config.as_bytes());
    pack.project.write(
        "theirs/modpack.json",
        r#"{"name":"theirs","version":"1","minecraft":"1.21.1","loader":"neoforge","loaderVersion":"21.1.1","formatVersion":1}"#,
    );
    pack.project.write(
        "theirs/index.json",
        &format!(r#"{{"files":[{{"path":"overrides/config/theirs.toml","sha1":"{sha1}"}}]}}"#),
    );
    pack.project
        .write("theirs/overrides/config/theirs.toml", config);
    pack.build().await;

    let listed = lines(&pack.changes().await.changes);

    assert!(
        !listed.iter().any(|line| line.contains("theirs/")),
        "{listed:?}"
    );
}

#[tokio::test]
async fn an_edit_of_the_manifest_after_listing_stops_the_pull() {
    let pack = Pack::new(&format!("dir mods {{\n}}\n{CLIENT}"));
    pack.build().await;
    pack.project
        .write("build/client/mods/other.jar", "other mod");
    let found = pack.changes().await;
    let manifest = pack.project.read("mcman.kdl");
    pack.project
        .write("mcman.kdl", &format!("{manifest}// a note\n"));

    let project = pack.loaded().await;
    let error = apply_changes(&pack.context().await, &project, &found, &found.changes)
        .await
        .expect_err("the manifest moved on");

    assert!(error.to_string().contains("pull again"), "{error}");
    assert!(!pack.project.read("mcman.kdl").contains("other-mod"));
}

#[tokio::test]
async fn only_a_built_folder_target_can_be_pulled_from() {
    let pack = Pack::new(&format!(
        "{CLIENT}target pack path=\"build/pack\" type=packwiz\n"
    ));
    let project = pack.loaded().await;
    let unbuilt = BuiltFolder::of_target(&project, "client")
        .await
        .err()
        .expect("nothing was built");
    assert!(
        unbuilt.to_string().contains("mcman build client"),
        "{unbuilt}"
    );

    pack.build().await;
    let built = BuiltFolder::of_target(&project, "pack")
        .await
        .expect("the pack was built");
    let refused = find_changes(
        &pack.context().await,
        &project,
        &built,
        &ChangeCache::default(),
        &TaskReporter::open(),
    )
    .await
    .err()
    .expect("a packwiz pack is not a game folder");
    assert!(refused.to_string().contains("packwiz"), "{refused}");
}
