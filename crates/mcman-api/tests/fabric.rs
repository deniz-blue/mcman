mod common;

use common::{fixture, http, TestServer};
use mcman_api::fabric::{FabricMetaClient, FabricProfile};
use mcman_io::checksum::ChecksumAlgorithm;

fn profile(name: &str) -> FabricProfile {
    serde_json::from_str(&fixture(name)).expect("the profile parses")
}

#[test]
fn client_profile_has_an_id_and_libraries() {
    let profile = profile("fabric-client-profile.json");

    assert_eq!(profile.id, "fabric-loader-0.20.1-1.21.1");

    let asm = &profile.libraries[0];
    assert_eq!(asm.name.to_string(), "org.ow2.asm:asm:9.10.1");
    assert_eq!(asm.url, "https://maven.fabricmc.net/");
    assert_eq!(asm.size, Some(126_151));
}

#[test]
fn library_checksums_list_every_digest_the_profile_has() {
    let profile = profile("fabric-client-profile.json");
    let checksums = profile.libraries[0].checksums().unwrap().unwrap();

    assert_eq!(
        checksums.get(ChecksumAlgorithm::Sha1),
        Some("ada2141c0cc52ee8f5c48cd5fa4ce0e794f22236")
    );
    assert!(checksums.has_every_algorithm());
}

#[test]
fn library_without_digests_has_no_checksums() {
    let library: mcman_api::fabric::FabricLibrary =
        serde_json::from_str(r#"{"name":"a:b:1","url":"https://example.invalid/"}"#).unwrap();

    assert!(library.checksums().unwrap().is_none());
}

#[tokio::test]
async fn the_client_profile_is_fetched_from_the_loader_endpoint() {
    let json = fixture("fabric-client-profile.json");
    let server = TestServer::serving(&[(
        "/v2/versions/loader/1.21.1/0.20.1/profile/json",
        json.as_bytes(),
    )]);
    let client = FabricMetaClient::with_base_url(http(), &server.url);

    let document = client
        .client_profile_document("1.21.1", "0.20.1")
        .await
        .unwrap();

    assert_eq!(document.profile.id, "fabric-loader-0.20.1-1.21.1");
    assert_eq!(document.json["inheritsFrom"], "1.21.1");
}
