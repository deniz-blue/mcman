mod common;

use common::building::build_all;
use mcman_resolve::reuse::LockfileReuse;
use mcman_test_support::{fake_server::FakeServer, scratch_project::ScratchProject};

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

    build_all(&project, LockfileReuse::Prefer)
        .await
        .expect("the build");

    assert_eq!(server.requests(), ["/x.jar"]);
    assert_eq!(project.read("one/x.jar"), "jar bytes");
    assert_eq!(project.read("two/renamed.jar"), "jar bytes");
    assert_eq!(project.read("three/renamed.jar"), "jar bytes");
}
