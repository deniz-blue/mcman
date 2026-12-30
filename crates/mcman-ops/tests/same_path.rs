mod common;

use common::building::build_all;
use std::{fs::File, io::Read};

use mcman_resolve::reuse::LockfileReuse;
use mcman_test_support::scratch_project::ScratchProject;

async fn pack_with_options() -> ScratchProject {
    let pack = ScratchProject::new(
        r#"
platform minecraft version="1.21.1"
use file "./options.txt"
target "pack" path="./pack" type="packwiz"
"#,
    );
    pack.write("options.txt", "from the pack");
    build_all(&pack, LockfileReuse::Prefer)
        .await
        .expect("the pack builds");
    pack
}

fn including(pack: &ScratchProject, rest: &str) -> ScratchProject {
    let project = ScratchProject::new(&format!(
        r#"
platform minecraft version="1.21.1"
include packwiz "{}"
{rest}
"#,
        pack.path("pack/pack.toml").display()
    ));
    project.write("options.txt", "mine");
    project
}

#[tokio::test]
async fn a_use_replaces_an_included_file_on_every_build() {
    let pack = pack_with_options().await;
    let project = including(
        &pack,
        "use file \"./options.txt\"\ntarget out path=\"./out\"",
    );

    for _ in 0..3 {
        build_all(&project, LockfileReuse::Prefer)
            .await
            .expect("the project builds");

        assert_eq!(project.read("out/options.txt"), "mine");
    }
}

#[tokio::test]
async fn a_use_for_one_side_leaves_the_included_file_to_the_other() {
    let pack = pack_with_options().await;
    let project = including(
        &pack,
        r#"
meta version="1.0.0"
use file "./options.txt" meta:side=client
target out path="./out" type=mrpack
"#,
    );

    build_all(&project, LockfileReuse::Prefer)
        .await
        .expect("the project builds");

    let archive = File::open(project.path("out/out.mrpack")).expect("the mrpack");
    let mut archive = zip::ZipArchive::new(archive).expect("a zip");
    let mut text_of = |name: &str| {
        let mut text = String::new();
        archive
            .by_name(name)
            .expect("the entry")
            .read_to_string(&mut text)
            .expect("a text file");
        text
    };
    assert_eq!(text_of("client-overrides/options.txt"), "mine");
    assert_eq!(text_of("server-overrides/options.txt"), "from the pack");
}

#[tokio::test]
async fn two_uses_with_different_files_at_one_path_are_refused() {
    let project = ScratchProject::new(
        r#"
use file "./a/options.txt"
use file "./b/options.txt"
target out path="./out"
"#,
    );
    project.write("a/options.txt", "a");
    project.write("b/options.txt", "b");

    let error = build_all(&project, LockfileReuse::Prefer)
        .await
        .expect_err("only one of them can be installed");

    let cause = error.root_cause().to_string();
    assert!(
        cause.ends_with("put different files at `options.txt`"),
        "{cause}"
    );
    assert!(!project.path("out").exists());
}
