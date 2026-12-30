mod common;

use common::{fake_server::FakeServer, ScratchProject};
use mcman_ops::resolve::reuse::LockfileReuse;

#[tokio::test]
async fn targets_share_one_download_of_the_same_url() {
    let server = FakeServer::start([("/x.jar", "jar bytes")]);
    let project = ScratchProject::new(&format!(
        r#"
group a {{
    use download "{url}/x.jar"
    target "one" path="./one"
}}
group b {{
    use download "{url}/x.jar" path="renamed.jar"
    target "two" path="./two"
    target "three" path="./three"
}}
"#,
        url = server.url
    ));

    project
        .build(LockfileReuse::Prefer)
        .await
        .expect("the build");

    assert_eq!(server.requests(), ["/x.jar"]);
    assert_eq!(project.read("one/x.jar"), "jar bytes");
    assert_eq!(project.read("two/renamed.jar"), "jar bytes");
    assert_eq!(project.read("three/renamed.jar"), "jar bytes");
}
