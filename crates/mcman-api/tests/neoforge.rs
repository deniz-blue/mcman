mod common;

use std::{io::Write, path::Path};

use common::{fixture, http, TestServer};
use mcman_api::{
    neoforge::{
        NeoForgeClient, NeoForgeDataValue, NeoForgeInstallProfile, NeoForgeInstaller,
        NeoForgeInstallerError, NeoForgeLibrary, NeoForgeSide, NeoForgeVersionJson,
    },
    ApiError,
};
use mcman_io::{checksum::ChecksumAlgorithm, download::FileDownload};

const VERSION: &str = "21.1.265";

fn profile() -> NeoForgeInstallProfile {
    serde_json::from_str(&fixture("neoforge-install-profile.json")).expect("the profile parses")
}

fn version_json() -> NeoForgeVersionJson {
    serde_json::from_str(&fixture("neoforge-version.json")).expect("the version JSON parses")
}

fn write_installer(path: &Path, entries: &[(&str, String)]) {
    let mut archive = zip::ZipWriter::new(std::fs::File::create(path).unwrap());

    for (name, contents) in entries {
        archive
            .start_file(*name, zip::write::FileOptions::default())
            .unwrap();
        archive.write_all(contents.as_bytes()).unwrap();
    }

    archive.finish().unwrap();
}

#[test]
fn install_profile_lists_libraries_with_path_url_and_sha1() {
    let profile = profile();
    let first = &profile.libraries[0];
    let artifact = &first.downloads.artifact;

    assert_eq!(profile.version, "neoforge-21.1.265");
    assert_eq!(profile.minecraft, "1.21.1");
    assert_eq!(profile.json, "/version.json");
    assert_eq!(profile.libraries.len(), 70);
    assert_eq!(
        first.name.to_string(),
        "net.neoforged.fancymodloader:earlydisplay:4.0.45"
    );
    assert_eq!(
        artifact.path,
        "net/neoforged/fancymodloader/earlydisplay/4.0.45/earlydisplay-4.0.45.jar"
    );
    assert_eq!(
        artifact.download.sha1,
        "dc7a8b1370054dd0e2d70c1db4ddf4092793c115"
    );
    assert_eq!(artifact.download.size, 261719);
    assert!(artifact
        .download
        .url
        .starts_with("https://maven.neoforged.net/releases/"));
}

#[test]
fn install_profile_data_is_typed_by_how_the_value_is_written() {
    let profile = profile();
    let mappings = &profile.data["MAPPINGS"];
    let binary_patch = &profile.data["BINPATCH"];

    assert_eq!(
        mappings.client,
        NeoForgeDataValue::MavenArtifact(
            "net.neoforged:neoform:1.21.1-20240808.144430:mappings@txt"
                .parse()
                .unwrap()
        )
    );
    assert_eq!(
        binary_patch.server,
        NeoForgeDataValue::InstallerFile("/data/server.lzma".to_owned())
    );
    assert_eq!(profile.data.len(), 10);
}

#[test]
fn data_values_cover_literals_and_reject_a_broken_coordinate() {
    let literal = |text: &str| NeoForgeDataValue::try_from(text.to_owned());

    assert_eq!(
        literal("'abc'").unwrap(),
        NeoForgeDataValue::Literal("abc".to_owned())
    );
    assert_eq!(
        literal("abc").unwrap(),
        NeoForgeDataValue::Literal("abc".to_owned())
    );
    assert!(literal("[not-a-coordinate]").is_err());
}

#[test]
fn processors_know_which_side_they_run_on() {
    let profile = profile();
    let server_only = &profile.processors[0];
    let both = profile
        .processors
        .iter()
        .find(|processor| processor.sides.is_none())
        .unwrap();

    assert!(server_only.runs_on(NeoForgeSide::Server));
    assert!(!server_only.runs_on(NeoForgeSide::Client));
    assert!(both.runs_on(NeoForgeSide::Client) && both.runs_on(NeoForgeSide::Server));
    assert_eq!(profile.processors.len(), 10);
    assert_eq!(
        server_only.jar.to_string(),
        "net.neoforged.installertools:installertools:2.1.2"
    );
    assert!(server_only.classpath.len() > 5);
    assert!(server_only.args.contains(&"EXTRACT_FILES".to_owned()));
}

#[test]
fn version_json_has_the_main_class_arguments_and_libraries() {
    let version = version_json();

    assert_eq!(version.id, "neoforge-21.1.265");
    assert_eq!(version.inherits_from, "1.21.1");
    assert_eq!(
        version.main_class,
        "cpw.mods.bootstraplauncher.BootstrapLauncher"
    );
    assert_eq!(version.libraries.len(), 47);
    assert!(version.arguments.game.len() > 4);
}

#[tokio::test]
async fn installer_is_read_from_the_json_files_inside_the_jar() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("installer.jar");
    write_installer(
        &path,
        &[
            (
                "install_profile.json",
                fixture("neoforge-install-profile.json"),
            ),
            ("version.json", fixture("neoforge-version.json")),
        ],
    );

    let installer = NeoForgeInstaller::read(&path).await.unwrap();

    assert_eq!(installer.profile.libraries.len(), 70);
    assert_eq!(installer.version.id, "neoforge-21.1.265");
}

#[tokio::test]
async fn installer_without_its_version_json_names_the_missing_entry() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("installer.jar");
    write_installer(
        &path,
        &[(
            "install_profile.json",
            fixture("neoforge-install-profile.json"),
        )],
    );

    let error = NeoForgeInstaller::read(&path).await.unwrap_err();

    assert!(
        matches!(&error, NeoForgeInstallerError::MissingEntry { entry, .. } if entry == "version.json"),
        "{error:?}"
    );
}

#[tokio::test]
async fn a_file_that_is_not_a_zip_is_an_error() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("installer.jar");
    std::fs::write(&path, b"not a zip").unwrap();

    let error = NeoForgeInstaller::read(&path).await.unwrap_err();

    assert!(
        matches!(error, NeoForgeInstallerError::Zip { .. }),
        "{error:?}"
    );
}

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

#[tokio::test]
async fn installer_download_is_checked_against_the_sha1_sidecar() {
    let body = b"installer bytes".as_slice();
    let sidecar = ChecksumAlgorithm::Sha1.digest(body);
    let jar = "/net/neoforged/neoforge/21.1.265/neoforge-21.1.265-installer.jar";
    let sidecar_path = format!("{jar}.sha1");
    let server = TestServer::serving(&[(jar, body), (&sidecar_path, sidecar.as_bytes())]);
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("installer.jar");

    let result = NeoForgeClient::with_base_url(http(), &server.url)
        .download_installer("1.21.1", VERSION, &destination)
        .await;

    assert!(matches!(result.unwrap(), FileDownload::Downloaded(_)));
    assert_eq!(std::fs::read(&destination).unwrap(), body);
}

#[tokio::test]
async fn library_download_uses_the_url_sha1_and_size_in_the_profile() {
    let body = b"library bytes".as_slice();
    let server = TestServer::serving(&[("/lib/a.jar", body)]);
    let json = format!(
        r#"{{"name":"a:b:1","downloads":{{"artifact":{{"path":"a/b/1/b-1.jar","url":"{}/lib/a.jar","sha1":"{}","size":{}}}}}}}"#,
        server.url,
        ChecksumAlgorithm::Sha1.digest(body),
        body.len()
    );
    let library: NeoForgeLibrary = serde_json::from_str(&json).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join(&library.downloads.artifact.path);

    let result = NeoForgeClient::new(http())
        .download_library(&library, &destination)
        .await;

    assert!(matches!(result.unwrap(), FileDownload::Downloaded(_)));
    assert_eq!(std::fs::read(&destination).unwrap(), body);
}

#[tokio::test]
async fn library_with_a_bad_hash_is_rejected() {
    let server = TestServer::serving(&[("/lib/a.jar", b"other bytes".as_slice())]);
    let json = format!(
        r#"{{"name":"a:b:1","downloads":{{"artifact":{{"path":"p","url":"{}/lib/a.jar","sha1":"{}","size":11}}}}}}"#,
        server.url,
        ChecksumAlgorithm::Sha1.digest(b"library bytes"),
    );
    let library: NeoForgeLibrary = serde_json::from_str(&json).unwrap();
    let directory = tempfile::tempdir().unwrap();

    let error = NeoForgeClient::new(http())
        .download_library(&library, &directory.path().join("a.jar"))
        .await
        .unwrap_err();

    assert!(matches!(error, ApiError::Download(_)), "{error:?}");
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
