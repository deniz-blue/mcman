mod common;

use common::{fixture, http, TestServer};
use mcman_api::{
    mojang::{
        rules_allow, MojangClient, MojangDownload, MojangEnvironment, MojangOs, MojangVersion,
        MojangVersionDetails, MojangVersionManifest, MojangVersionType,
    },
    ApiError,
};
use mcman_io::{checksum::ChecksumAlgorithm, download::FileDownload};

fn details(name: &str) -> MojangVersionDetails {
    serde_json::from_str(&fixture(name)).expect("the version JSON parses")
}

fn environment(os: MojangOs, arch: &str) -> MojangEnvironment {
    MojangEnvironment {
        os,
        arch: arch.to_owned(),
        features: Default::default(),
    }
}

#[test]
fn manifest_entries_carry_the_version_json_checksum() {
    let manifest: MojangVersionManifest =
        serde_json::from_str(&fixture("mojang-manifest.json")).unwrap();
    let version = manifest.find("1.21.1").expect("1.21.1 is listed");

    assert_eq!(version.sha1, "eafaa9495030e6a333c5e815cd0973fefc9fd849");
    assert!(manifest.find("0.0").is_none());
}

#[test]
fn modern_version_has_downloads_java_and_arguments() {
    let version = details("1.21.1.json");

    assert_eq!(version.main_class, "net.minecraft.client.main.Main");
    assert_eq!(version.java_version.as_ref().unwrap().major_version, 21);
    assert_eq!(version.downloads.client.size, 26836906);
    assert_eq!(
        version.downloads.server.as_ref().unwrap().sha1,
        "59353fb40c36d304f2035d51e7d6e6baa98dc05c"
    );
    assert!(version.downloads.client_mappings.is_some());
    assert!(version.downloads.server_mappings.is_some());
    assert!(version.minecraft_arguments.is_none());

    let arguments = version.arguments.expect("1.21.1 has structured arguments");
    let linux = environment(MojangOs::Linux, "x86_64");
    let jvm: Vec<&str> = arguments
        .jvm
        .iter()
        .flat_map(|argument| argument.values(&linux))
        .map(String::as_str)
        .collect();

    assert!(jvm.contains(&"-cp"));
    assert!(!jvm.contains(&"-XstartOnFirstThread"));
}

#[test]
fn old_version_has_legacy_arguments_and_no_mappings() {
    let version = details("1.7.10.json");

    assert!(version.arguments.is_none());
    assert!(version
        .minecraft_arguments
        .unwrap()
        .starts_with("--username"));
    assert!(version.downloads.client_mappings.is_none());
    assert!(version.downloads.windows_server.is_some());
}

#[test]
fn library_rules_follow_the_os() {
    let version = details("1.21.1.json");
    let bridge = version
        .libraries
        .iter()
        .find(|library| library.name == "ca.weblite:java-objc-bridge:1.1")
        .unwrap();

    assert!(bridge.is_allowed(&environment(MojangOs::Osx, "aarch64")));
    assert!(!bridge.is_allowed(&environment(MojangOs::Linux, "x86_64")));
}

#[test]
fn disallow_after_allow_removes_the_library_on_that_os() {
    let version = details("1.12.2.json");
    let lwjgl = version
        .libraries
        .iter()
        .find(|library| library.name.starts_with("org.lwjgl.lwjgl:lwjgl:"))
        .unwrap();

    assert!(lwjgl.is_allowed(&environment(MojangOs::Linux, "x86_64")));
    assert!(!lwjgl.is_allowed(&environment(MojangOs::Osx, "x86_64")));
    assert!(rules_allow(&[], &environment(MojangOs::Osx, "x86_64")));
}

#[test]
fn natives_resolve_to_the_classifier_for_the_os() {
    let version = details("1.7.10.json");
    let linux = environment(MojangOs::Linux, "x86_64");
    let jinput = version
        .libraries
        .iter()
        .find(|library| library.name == "net.java.jinput:jinput-platform:2.0.5")
        .unwrap();

    assert_eq!(jinput.native_classifier(&linux).unwrap(), "natives-linux");
    assert_eq!(
        jinput.native_artifact(&linux).unwrap().path,
        "net/java/jinput/jinput-platform/2.0.5/jinput-platform-2.0.5-natives-linux.jar"
    );
    assert!(jinput.downloads.as_ref().unwrap().artifact.is_none());
}

#[test]
fn native_classifier_fills_in_the_architecture() {
    let library: mcman_api::mojang::MojangLibrary =
        serde_json::from_str(r#"{"name":"a:b:1","natives":{"windows":"natives-windows-${arch}"}}"#)
            .unwrap();

    assert_eq!(
        library
            .native_classifier(&environment(MojangOs::Windows, "x86_64"))
            .unwrap(),
        "natives-windows-64"
    );
    assert_eq!(
        library
            .native_classifier(&environment(MojangOs::Windows, "x86"))
            .unwrap(),
        "natives-windows-32"
    );
}

fn download_of(body: &[u8], path: &str, server: &TestServer) -> MojangDownload {
    MojangDownload {
        url: format!("{}{path}", server.url),
        sha1: ChecksumAlgorithm::Sha1.digest(body),
        size: body.len() as u64,
    }
}

#[tokio::test]
async fn download_verifies_and_is_skipped_when_present() {
    let body = b"server jar".as_slice();
    let server = TestServer::serving(&[("/server.jar", body)]);
    let client = MojangClient::new(http());
    let download = download_of(body, "/server.jar", &server);
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("nested").join("server.jar");

    let first = client.download(&download, &destination).await.unwrap();
    let second = client.download(&download, &destination).await.unwrap();

    assert!(matches!(first, FileDownload::Downloaded(_)));
    assert!(matches!(second, FileDownload::AlreadyPresent));
    assert_eq!(std::fs::read(&destination).unwrap(), body);
    assert_eq!(server.requests(), 1);
}

#[tokio::test]
async fn download_rejects_a_body_that_does_not_match() {
    let server = TestServer::serving(&[("/server.jar", b"tampered".as_slice())]);
    let client = MojangClient::new(http());
    let expected = b"original";
    let download = download_of(expected, "/server.jar", &server);
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("server.jar");

    let result = client.download(&download, &destination).await;

    assert!(result.is_err());
    assert!(!destination.exists());
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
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

    assert_eq!(details.id, "1.21.1");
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
