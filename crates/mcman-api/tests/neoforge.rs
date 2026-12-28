mod common;

use common::{http, TestServer};
use mcman_api::neoforge::NeoForgeClient;

const VERSION: &str = "21.1.265";

#[test]
fn installer_is_the_installer_classifier_of_the_neoforge_artifact() {
    let coordinate = NeoForgeClient::installer_coordinate("1.21.1", VERSION);

    assert_eq!(
        coordinate.path(),
        "net/neoforged/neoforge/21.1.265/neoforge-21.1.265-installer.jar"
    );
}

#[test]
fn neoforge_for_1_20_1_is_published_under_forges_artifact_name() {
    let coordinate = NeoForgeClient::installer_coordinate("1.20.1", "47.1.106");

    assert_eq!(
        coordinate.path(),
        "net/neoforged/forge/1.20.1-47.1.106/forge-1.20.1-47.1.106-installer.jar"
    );
}

fn maven_metadata(artifact: &str, versions: &[&str]) -> String {
    let listed: String = versions
        .iter()
        .map(|version| format!("<version>{version}</version>"))
        .collect();

    format!(
        "<metadata><groupId>net.neoforged</groupId><artifactId>{artifact}</artifactId><versioning><versions>{listed}</versions></versioning></metadata>"
    )
}

#[tokio::test]
async fn each_minecraft_version_gets_its_own_neoforge_versions() {
    let current = maven_metadata("neoforge", &["20.2.1", "21.1.9", "21.1.265", "21.10.1"]);
    let forge_named = maven_metadata("forge", &["1.20.1-47.1.5", "1.20.1-47.1.106", "47.1.82"]);
    let server = TestServer::serving(&[
        (
            "/net/neoforged/neoforge/maven-metadata.xml",
            current.as_bytes(),
        ),
        (
            "/net/neoforged/forge/maven-metadata.xml",
            forge_named.as_bytes(),
        ),
    ]);
    let client = NeoForgeClient::with_base_url(http(), &server.url);

    assert_eq!(
        client.versions_for("1.21.1").await.unwrap(),
        ["21.1.9", "21.1.265"]
    );
    assert_eq!(
        client.versions_for("1.20.1").await.unwrap(),
        ["47.1.5", "47.1.106"]
    );
}
