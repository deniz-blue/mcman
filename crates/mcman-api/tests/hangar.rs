mod common;

use common::{http, TestServer};
use mcman_api::hangar::{HangarClient, HangarPlatform};

const PROJECT: &str = "odd name?#";

#[tokio::test]
async fn the_project_is_encoded_in_every_version_url() {
    let server = TestServer::serving(&[
        (
            "/projects/odd%20name%3F%23/versions?channel=Release&platform=PAPER&limit=1",
            br#"{"result":[]}"#,
        ),
        (
            "/projects/odd%20name%3F%23/versions/1.0",
            br#"{"name":"1.0","downloads":{}}"#,
        ),
    ]);
    let hangar = HangarClient::with_base_url(http(), &server.url);

    let latest = hangar
        .latest_release(PROJECT, HangarPlatform::Paper, None)
        .await
        .expect("answers");
    let version = hangar.version(PROJECT, "1.0").await.expect("answers");

    assert!(latest.is_some(), "the latest release was not found");
    assert!(version.is_some(), "the version was not found");
}
