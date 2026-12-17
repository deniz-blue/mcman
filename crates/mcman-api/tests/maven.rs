mod common;

use common::{http, TestServer};
use mcman_api::maven::{MavenClient, MavenCoordinate};
use mcman_io::{checksum::ChecksumAlgorithm, download::FileDownload};

fn coordinate(text: &str) -> MavenCoordinate {
    text.parse().expect("a valid coordinate")
}

#[test]
fn coordinate_without_classifier_or_extension_is_a_jar() {
    let coordinate = coordinate("net.fabricmc:fabric-loader:0.20.1");

    assert_eq!(coordinate.group, "net.fabricmc");
    assert_eq!(coordinate.artifact, "fabric-loader");
    assert_eq!(coordinate.version, "0.20.1");
    assert_eq!(
        coordinate.path(),
        "net/fabricmc/fabric-loader/0.20.1/fabric-loader-0.20.1.jar"
    );
}

#[test]
fn coordinate_with_classifier_and_extension() {
    let coordinate = coordinate("org.lwjgl:lwjgl:3.3.3:natives-linux@zip");

    assert_eq!(coordinate.classifier.as_deref(), Some("natives-linux"));
    assert_eq!(coordinate.file_name(), "lwjgl-3.3.3-natives-linux.zip");
    assert_eq!(
        coordinate.to_string(),
        "org.lwjgl:lwjgl:3.3.3:natives-linux@zip"
    );
}

#[test]
fn coordinate_with_only_an_extension() {
    let coordinate = coordinate("net.minecraft:server:1.21.1@txt");

    assert_eq!(coordinate.classifier, None);
    assert_eq!(coordinate.file_name(), "server-1.21.1.txt");
}

#[test]
fn malformed_coordinates_are_rejected() {
    for text in [
        "",
        "a:b",
        "a:b:",
        "a::c",
        "a:b:c:d:e",
        "a:b:c@",
        "a:b:c:@jar",
    ] {
        assert!(text.parse::<MavenCoordinate>().is_err(), "`{text}`");
    }
}

#[test]
fn coordinates_serialize_as_text() {
    let json = serde_json::to_string(&coordinate("a.b:c:1:d@zip")).unwrap();
    let back: MavenCoordinate = serde_json::from_str(&json).unwrap();

    assert_eq!(json, "\"a.b:c:1:d@zip\"");
    assert_eq!(back, coordinate("a.b:c:1:d@zip"));
}

#[test]
fn artifact_url_ignores_a_trailing_slash_on_the_repository() {
    let client = MavenClient::new(http(), "https://repo.example/maven/");

    assert_eq!(
        client.artifact_url(&coordinate("a.b:c:1")),
        "https://repo.example/maven/a/b/c/1/c-1.jar"
    );
}

const JAR_PATH: &str = "/a/b/c/1/c-1.jar";

fn sidecar_for(body: &[u8]) -> String {
    format!("{}  c-1.jar\n", ChecksumAlgorithm::Sha1.digest(body))
}

#[tokio::test]
async fn download_checks_the_sha1_sidecar_and_skips_a_file_already_there() {
    let body = b"jar bytes".as_slice();
    let sidecar = sidecar_for(body);
    let server = TestServer::serving(&[
        (JAR_PATH, body),
        ("/a/b/c/1/c-1.jar.sha1", sidecar.as_bytes()),
    ]);
    let client = MavenClient::new(http(), &server.url);
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("c-1.jar");

    let first = client.download(&coordinate("a.b:c:1"), &destination).await;
    let second = client.download(&coordinate("a.b:c:1"), &destination).await;

    assert!(matches!(first.unwrap(), FileDownload::Downloaded(_)));
    assert!(matches!(second.unwrap(), FileDownload::AlreadyPresent));
    assert_eq!(std::fs::read(&destination).unwrap(), body);
    assert_eq!(server.requests(), 3);
}

#[tokio::test]
async fn download_fails_when_the_file_does_not_match_the_sidecar() {
    let sidecar = sidecar_for(b"what the repository promised");
    let server = TestServer::serving(&[
        (JAR_PATH, b"something else".as_slice()),
        ("/a/b/c/1/c-1.jar.sha1", sidecar.as_bytes()),
    ]);
    let client = MavenClient::new(http(), &server.url);
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("c-1.jar");

    let result = client.download(&coordinate("a.b:c:1"), &destination).await;

    assert!(result.is_err());
    assert!(!destination.exists());
}

#[tokio::test]
async fn download_replaces_a_file_with_the_wrong_content() {
    let body = b"jar bytes".as_slice();
    let sidecar = sidecar_for(body);
    let server = TestServer::serving(&[
        (JAR_PATH, body),
        ("/a/b/c/1/c-1.jar.sha1", sidecar.as_bytes()),
    ]);
    let client = MavenClient::new(http(), &server.url);
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("c-1.jar");
    std::fs::write(&destination, b"stale").unwrap();

    let result = client.download(&coordinate("a.b:c:1"), &destination).await;

    assert!(matches!(result.unwrap(), FileDownload::Downloaded(_)));
    assert_eq!(std::fs::read(&destination).unwrap(), body);
}

#[tokio::test]
async fn a_missing_sidecar_is_an_error() {
    let server = TestServer::serving(&[(JAR_PATH, b"jar bytes".as_slice())]);
    let client = MavenClient::new(http(), &server.url);
    let directory = tempfile::tempdir().unwrap();

    let result = client
        .download(&coordinate("a.b:c:1"), &directory.path().join("c-1.jar"))
        .await;

    assert!(result.is_err());
}
