mod common;

use common::http;
use mcman_api::{
    fabric::FabricMetaClient,
    hangar::{HangarClient, HangarPlatform},
    maven::{MavenClient, MavenCoordinate},
    mojang::{MojangClient, MojangDownload},
    neoforge::{NeoForgeClient, NeoForgeInstaller},
};
use mcman_io::download::FileDownload;

const MINECRAFT: &str = "1.21.1";
const FABRIC_LOADER: &str = "0.20.1";

#[tokio::test]
#[ignore = "requests piston-meta.mojang.com and libraries.minecraft.net"]
async fn mojang_version_details_and_a_small_library_download() {
    let client = MojangClient::new(http());
    let manifest = client.version_manifest().await.unwrap();
    let details = client
        .version_details(manifest.find(MINECRAFT).unwrap())
        .await
        .unwrap();
    let smallest: MojangDownload = details
        .libraries
        .iter()
        .filter_map(|library| library.downloads.as_ref()?.artifact.as_ref())
        .map(|artifact| artifact.download.clone())
        .min_by_key(|download| download.size)
        .unwrap();
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("library.jar");

    let downloaded = client.download(&smallest, &destination).await.unwrap();
    let again = client.download(&smallest, &destination).await.unwrap();

    assert_eq!(details.java_version.unwrap().major_version, 21);
    assert!(details.downloads.server.is_some());
    assert!(matches!(downloaded, FileDownload::Downloaded(_)));
    assert!(matches!(again, FileDownload::AlreadyPresent));
    assert_eq!(
        std::fs::metadata(&destination).unwrap().len(),
        smallest.size
    );
}

#[tokio::test]
#[ignore = "requests meta.fabricmc.net"]
async fn fabric_client_profile() {
    let client = FabricMetaClient::new(http());

    let profile = client
        .client_profile(MINECRAFT, FABRIC_LOADER)
        .await
        .unwrap();

    assert_eq!(profile.inherits_from, MINECRAFT);
    assert!(profile.main_class.ends_with("KnotClient"));
}

#[tokio::test]
#[ignore = "requests meta.fabricmc.net and maven.fabricmc.net"]
async fn fabric_server_profile_and_a_small_library_download() {
    let client = FabricMetaClient::new(http());
    let profile = client
        .server_profile(MINECRAFT, FABRIC_LOADER)
        .await
        .unwrap();
    let smallest = profile
        .libraries
        .iter()
        .min_by_key(|library| library.size.unwrap_or(u64::MAX))
        .unwrap();
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("library.jar");

    let downloaded = client.download_library(smallest, &destination).await;

    assert!(profile.main_class.ends_with("KnotServer"));
    assert!(matches!(downloaded.unwrap(), FileDownload::Downloaded(_)));
}

#[tokio::test]
#[ignore = "requests maven.fabricmc.net"]
async fn maven_download_checked_against_the_sha1_sidecar() {
    let client = MavenClient::new(http(), "https://maven.fabricmc.net");
    let coordinate: MavenCoordinate = "org.ow2.asm:asm:9.10.1".parse().unwrap();
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("asm.jar");

    let downloaded = client.download(&coordinate, &destination).await.unwrap();
    let again = client.download(&coordinate, &destination).await.unwrap();

    assert!(matches!(downloaded, FileDownload::Downloaded(_)));
    assert!(matches!(again, FileDownload::AlreadyPresent));
    assert_eq!(std::fs::metadata(&destination).unwrap().len(), 126151);
}

#[tokio::test]
#[ignore = "requests maven.neoforged.net"]
async fn neoforge_installer_and_a_small_library_download() {
    let client = NeoForgeClient::new(http());
    let directory = tempfile::tempdir().unwrap();
    let installer_path = directory.path().join("installer.jar");

    let downloaded = client
        .download_installer("1.21.1", "21.1.265", &installer_path)
        .await
        .unwrap();
    let installer = NeoForgeInstaller::read(&installer_path).await.unwrap();
    let smallest = installer
        .profile
        .libraries
        .iter()
        .min_by_key(|library| library.downloads.artifact.download.size)
        .unwrap();
    let library_path = directory.path().join("library.jar");
    let library = client.download_library(smallest, &library_path).await;

    assert!(matches!(downloaded, FileDownload::Downloaded(_)));
    assert_eq!(installer.profile.minecraft, "1.21.1");
    assert_eq!(installer.profile.libraries.len(), 70);
    assert_eq!(installer.profile.processors.len(), 10);
    assert_eq!(installer.version.inherits_from, "1.21.1");
    assert!(matches!(library.unwrap(), FileDownload::Downloaded(_)));
}

#[tokio::test]
#[ignore = "requests hangar.papermc.io"]
async fn hangar_latest_release_and_the_same_version_by_name() {
    let client = HangarClient::new(http());
    let latest = client
        .latest_release("ViaVersion", HangarPlatform::Paper, Some(MINECRAFT))
        .await
        .unwrap()
        .unwrap()
        .result
        .remove(0);

    let named = client
        .version("ViaVersion", &latest.name)
        .await
        .unwrap()
        .unwrap();

    let download = &named.downloads[&HangarPlatform::Paper];
    assert!(download.download_url.is_some() && download.file_info.is_some());
}
