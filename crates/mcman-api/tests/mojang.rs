mod common;

use common::{fixture, http, TestServer};
use mcman_api::{
    mojang::{MojangClient, MojangVersion, MojangVersionManifest, MojangVersionType},
    ApiError,
};
use mcman_io::checksum::ChecksumAlgorithm;

#[test]
fn manifest_entries_carry_the_version_json_checksum() {
    let manifest: MojangVersionManifest =
        serde_json::from_str(&fixture("mojang-manifest.json")).unwrap();
    let version = manifest.find("1.21.1").expect("1.21.1 is listed");

    assert_eq!(version.sha1, "eafaa9495030e6a333c5e815cd0973fefc9fd849");
    assert!(manifest.find("0.0").is_none());
}

fn listed_version(body: &[u8], server: &TestServer) -> MojangVersion {
    MojangVersion {
        id: "1.21.1".to_owned(),
        kind: MojangVersionType::Release,
        url: format!("{}/1.21.1.json", server.url),
        sha1: ChecksumAlgorithm::Sha1.digest(body),
        release_time: "2024-08-08T12:24:45+00:00".to_owned(),
    }
}

#[tokio::test]
async fn version_details_are_read_when_the_manifest_sha1_matches() {
    let json = fixture("1.21.1.json");
    let server = TestServer::serving(&[("/1.21.1.json", json.as_bytes())]);
    let version = listed_version(json.as_bytes(), &server);

    let details = MojangClient::new(http())
        .version_details(&version)
        .await
        .unwrap();

    assert_eq!(
        details.downloads.server.unwrap().sha1,
        "59353fb40c36d304f2035d51e7d6e6baa98dc05c"
    );
}

#[tokio::test]
async fn version_details_with_another_sha1_than_the_manifest_are_rejected() {
    let json = fixture("1.21.1.json");
    let server = TestServer::serving(&[("/1.21.1.json", json.as_bytes())]);
    let version = listed_version(b"what the manifest listed", &server);

    let error = MojangClient::new(http())
        .version_details(&version)
        .await
        .unwrap_err();

    assert!(matches!(error, ApiError::ChecksumMismatch(_)), "{error:?}");
}

#[tokio::test]
async fn version_details_that_match_but_are_not_json_are_an_error() {
    let body = b"not json".as_slice();
    let server = TestServer::serving(&[("/1.21.1.json", body)]);
    let version = listed_version(body, &server);

    let error = MojangClient::new(http())
        .version_details(&version)
        .await
        .unwrap_err();

    assert!(matches!(error, ApiError::InvalidJson { .. }), "{error:?}");
}
