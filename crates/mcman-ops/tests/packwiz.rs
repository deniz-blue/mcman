mod common;

use common::ScratchProject;
use mcman_ops::resolve::LockfileReuse;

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
async fn a_jar_listed_for_two_sides_is_refused() {
    let project = pack_with_one_jar_listed_twice("client", "server");

    let error = project
        .build(LockfileReuse::Prefer)
        .await
        .expect_err("one metafile cannot have both sides");

    assert_eq!(
        error.to_string(),
        "`mods/x.jar` is listed for side `client` and again for side `server`"
    );
    assert!(!project.path("out").exists());
}

#[tokio::test]
async fn a_jar_listed_twice_the_same_way_is_indexed_once() {
    let project = pack_with_one_jar_listed_twice("client", "client");

    project
        .build(LockfileReuse::Prefer)
        .await
        .expect("the project builds");

    let index = project.read("out/index.toml");
    assert_eq!(index.matches("mods/x.pw.toml").count(), 1, "{index}");
}
