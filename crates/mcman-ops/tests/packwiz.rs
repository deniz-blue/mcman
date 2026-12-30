mod common;

use common::building::build_all;
use mcman_resolve::{project::Project, reuse::LockfileReuse};
use mcman_test_support::scratch_project::ScratchProject;

fn pack_with_one_jar_listed_twice(first_side: &str, second_side: &str) -> ScratchProject {
    let jar = r#"use file "./x.jar" url="https://example.com/x.jar""#;
    let project = ScratchProject::new(&format!(
        r#"
platform minecraft version="1.21.1"
platform fabric loader="0.16.10"
dir mods {{
    {jar} meta:side={first_side}
    {jar} meta:side={second_side}
}}
target "pack" path="./out" type="packwiz"
"#
    ));
    project.write("x.jar", "jar bytes");
    project
}

#[tokio::test]
async fn a_jar_listed_for_each_side_is_packed_once_for_both() {
    let project = pack_with_one_jar_listed_twice("client", "server");

    build_all(&project, LockfileReuse::Prefer)
        .await
        .expect("the project builds");

    let index = project.read("out/index.toml");
    assert_eq!(index.matches("mods/x.pw.toml").count(), 1, "{index}");
    let metafile = project.read("out/mods/x.pw.toml");
    assert!(metafile.contains(r#"side = "both""#), "{metafile}");
}

#[tokio::test]
async fn a_jar_listed_twice_the_same_way_is_indexed_once() {
    let project = pack_with_one_jar_listed_twice("client", "client");

    build_all(&project, LockfileReuse::Prefer)
        .await
        .expect("the project builds");

    let index = project.read("out/index.toml");
    assert_eq!(index.matches("mods/x.pw.toml").count(), 1, "{index}");
}

#[tokio::test]
async fn the_index_is_in_the_order_packwiz_refresh_writes() {
    let as_packwiz_orders_them = [
        "Zeta.txt",
        "alpha.txt",
        "config-fabric/b.toml",
        "config.txt",
        "config/B.toml",
        "config/a.toml",
    ];
    let project = ScratchProject::new(
        r#"
platform minecraft version="1.21.1"
use folder "./files"
target "pack" path="./out" type="packwiz"
"#,
    );
    for path in as_packwiz_orders_them {
        project.write(&format!("files/{path}"), path);
    }

    build_all(&project, LockfileReuse::Prefer)
        .await
        .expect("the project builds");

    let index = project.read("out/index.toml");
    let listed: Vec<&str> = index
        .lines()
        .filter_map(|line| line.strip_prefix("file = "))
        .map(|quoted| quoted.trim_matches('"'))
        .collect();
    assert_eq!(listed, as_packwiz_orders_them);
}

#[tokio::test]
async fn a_pack_without_a_minecraft_version_is_warned_about() {
    let project = ScratchProject::new(
        r#"
target "pack" path="./pack" type="packwiz"
target "weave" path="./weave" type="packweave"
target "unsup" path="./unsup" type="unsup"
target "folder" path="./folder"
"#,
    );

    let loaded = Project::load(project.path("mcman.kdl"))
        .await
        .expect("the manifest loads");

    let warnings: Vec<String> = loaded
        .flat
        .warnings
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        warnings,
        [
            "target `pack` has no `platform minecraft`, so its packwiz pack names no Minecraft version",
            "target `weave` has no `platform minecraft`, so its packweave pack names no Minecraft version",
        ]
    );
}

#[tokio::test]
async fn a_download_players_keep_is_preserved_like_a_loose_file() {
    let project = ScratchProject::new(
        r#"
platform minecraft version="1.21.1"
use file "./options.txt" url="https://example.com/options.txt" meta:overwrite=#false
use file "./servers.dat" meta:overwrite=#false
use file "./x.jar" url="https://example.com/x.jar"
target "pack" path="./out" type="packwiz"
"#,
    );
    for file in ["options.txt", "servers.dat", "x.jar"] {
        project.write(file, file);
    }

    build_all(&project, LockfileReuse::Prefer)
        .await
        .expect("the project builds");

    let index = project.read("out/index.toml");
    let preserved: Vec<&str> = index
        .split("[[files]]")
        .filter(|entry| entry.contains("preserve = true"))
        .filter_map(|entry| entry.lines().find_map(|line| line.strip_prefix("file = ")))
        .collect();
    assert_eq!(
        preserved,
        [r#""options.pw.toml""#, r#""servers.dat""#],
        "{index}"
    );
}

const FLAVORS: &str = "[metafile.\"nothing-here\"]\nflavors = \"x\"\n";

fn assert_is_for_unsup(project: &ScratchProject) {
    let pack = project.read("out/pack.toml");
    assert!(pack.contains("unsup = \"1.2.7\""), "{pack}");
    assert_eq!(project.read("out/unsup.toml"), FLAVORS);
    assert_eq!(project.read("out/.packwizignore"), "unsup.toml\n");
    let index = project.read("out/index.toml");
    assert!(!index.contains("unsup.toml"), "{index}");
}

#[tokio::test]
async fn unsup_toml_and_its_version_survive_a_trip_through_packwiz() {
    let first = ScratchProject::new(
        r#"
meta unsup="1.2.7"
platform minecraft version="1.21.1"
use file "./a.txt"
use file "./unsup.toml"
target "pack" path="./out" type="packwiz"
"#,
    );
    first.write("a.txt", "a");
    first.write("unsup.toml", FLAVORS);
    build_all(&first, LockfileReuse::Prefer)
        .await
        .expect("the export");
    assert_is_for_unsup(&first);

    let second = ScratchProject::new(
        r#"
meta unsup="1.2.7"
platform minecraft version="1.21.1"
include packwiz "./source/pack.toml"
target "pack" path="./out" type="packwiz"
"#,
    );
    for name in ["pack.toml", "index.toml", "unsup.toml", "a.txt"] {
        second.write(
            &format!("source/{name}"),
            &first.read(&format!("out/{name}")),
        );
    }
    build_all(&second, LockfileReuse::Prefer)
        .await
        .expect("the include");
    assert_is_for_unsup(&second);
}
