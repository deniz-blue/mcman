mod common;

use common::{fixture, http, TestServer};
use mcman_api::fabric::{FabricMetaClient, FabricProfile};
use mcman_io::{checksum::ChecksumAlgorithm, download::FileDownload};

fn profile(name: &str) -> FabricProfile {
    serde_json::from_str(&fixture(name)).expect("the profile parses")
}

#[test]
fn client_profile_has_the_client_main_class_and_libraries() {
    let profile = profile("fabric-client-profile.json");

    assert_eq!(profile.id, "fabric-loader-0.20.1-1.21.1");
    assert_eq!(profile.inherits_from, "1.21.1");
    assert_eq!(
        profile.main_class,
        "net.fabricmc.loader.impl.launch.knot.KnotClient"
    );
    assert_eq!(profile.arguments.jvm.len(), 3);

    let asm = &profile.libraries[0];
    assert_eq!(asm.name.to_string(), "org.ow2.asm:asm:9.10.1");
    assert_eq!(asm.url, "https://maven.fabricmc.net/");
    assert_eq!(asm.size, Some(126151));
}

#[test]
fn server_profile_has_the_server_main_class() {
    let profile = profile("fabric-server-profile.json");

    assert_eq!(
        profile.main_class,
        "net.fabricmc.loader.impl.launch.knot.KnotServer"
    );
    assert!(!profile.libraries.is_empty());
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
async fn profiles_are_fetched_from_the_loader_endpoints() {
    let client_json = fixture("fabric-client-profile.json");
    let server_json = fixture("fabric-server-profile.json");
    let server = TestServer::serving(&[
        (
            "/v2/versions/loader/1.21.1/0.20.1/profile/json",
            client_json.as_bytes(),
        ),
        (
            "/v2/versions/loader/1.21.1/0.20.1/server/json",
            server_json.as_bytes(),
        ),
    ]);
    let client = FabricMetaClient::with_base_url(http(), &server.url);

    let client_profile = client.client_profile("1.21.1", "0.20.1").await.unwrap();
    let server_profile = client.server_profile("1.21.1", "0.20.1").await.unwrap();

    assert!(client_profile.main_class.ends_with("KnotClient"));
    assert!(server_profile.main_class.ends_with("KnotServer"));
}

#[tokio::test]
async fn library_download_uses_the_checksums_listed_in_the_profile() {
    let body = b"asm bytes".as_slice();
    let json = format!(
        r#"{{"name":"a.b:c:1","url":"@URL@/","size":{},"sha1":"{}"}}"#,
        body.len(),
        ChecksumAlgorithm::Sha1.digest(body)
    );
    let server = TestServer::serving(&[("/a/b/c/1/c-1.jar", body)]);
    let library = serde_json::from_str(&json.replace("@URL@", &server.url)).unwrap();
    let client = FabricMetaClient::with_base_url(http(), &server.url);
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("c-1.jar");

    let result = client.download_library(&library, &destination).await;

    assert!(matches!(result.unwrap(), FileDownload::Downloaded(_)));
    assert_eq!(std::fs::read(&destination).unwrap(), body);
    assert_eq!(server.requests(), 1);
}
