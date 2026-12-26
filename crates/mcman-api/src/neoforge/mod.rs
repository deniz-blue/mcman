use std::path::Path;

use mcman_io::download::FileDownload;
use reqwest_middleware::ClientWithMiddleware;

use crate::{
    maven::{MavenClient, MavenCoordinate, MavenMetadata, PublishedFile},
    mojang::download_listed,
    ApiError,
};

mod archive;
mod installer;

pub use installer::*;

pub const NEOFORGE_MAVEN: &str = "https://maven.neoforged.net/releases";
const NEOFORGE_GROUP: &str = "net.neoforged";
const NEOFORGE_ARTIFACT: &str = "neoforge";
// NeoForge for Minecraft 1.20.1 was published under Forge's artifact name, as `1.20.1-47.1.N`.
const FORGE_NAMED_ARTIFACT: &str = "forge";
const FORGE_NAMED_MINECRAFT: &str = "1.20.1";

pub struct NeoForgeClient {
    http: ClientWithMiddleware,
    maven: MavenClient,
}

impl NeoForgeClient {
    pub fn new(http: ClientWithMiddleware) -> Self {
        Self::with_base_url(http, NEOFORGE_MAVEN)
    }

    pub fn with_base_url(http: ClientWithMiddleware, base_url: impl Into<String>) -> Self {
        Self {
            maven: MavenClient::new(http.clone(), base_url),
            http,
        }
    }

    pub async fn metadata(&self) -> Result<MavenMetadata, ApiError> {
        self.maven.metadata(NEOFORGE_GROUP, NEOFORGE_ARTIFACT).await
    }

    pub async fn metadata_xml(&self) -> Result<String, ApiError> {
        self.maven
            .metadata_xml(NEOFORGE_GROUP, NEOFORGE_ARTIFACT)
            .await
    }

    pub fn installer_coordinate(minecraft: &str, version: &str) -> MavenCoordinate {
        let (artifact, version) = match minecraft == FORGE_NAMED_MINECRAFT {
            true => (FORGE_NAMED_ARTIFACT, format!("{minecraft}-{version}")),
            false => (NEOFORGE_ARTIFACT, version.to_owned()),
        };

        MavenCoordinate {
            group: NEOFORGE_GROUP.to_owned(),
            artifact: artifact.to_owned(),
            version,
            classifier: Some("installer".to_owned()),
            extension: None,
        }
    }

    pub async fn published_installer(
        &self,
        minecraft: &str,
        version: &str,
    ) -> Result<Option<PublishedFile>, ApiError> {
        self.maven
            .published(&Self::installer_coordinate(minecraft, version))
            .await
    }

    pub async fn download_installer(
        &self,
        minecraft: &str,
        version: &str,
        destination: &Path,
    ) -> Result<FileDownload, ApiError> {
        self.maven
            .download(&Self::installer_coordinate(minecraft, version), destination)
            .await
    }

    pub async fn download_library(
        &self,
        library: &NeoForgeLibrary,
        destination: &Path,
    ) -> Result<FileDownload, ApiError> {
        download_listed(
            &self.http,
            &library.downloads.artifact.download,
            destination,
        )
        .await
    }

    pub async fn versions(&self) -> Result<Vec<String>, ApiError> {
        Ok(self.metadata().await?.versions)
    }

    pub async fn versions_for(&self, minecraft: &str) -> Result<Vec<String>, ApiError> {
        if minecraft != FORGE_NAMED_MINECRAFT {
            let prefix = neoforge_version_prefix(minecraft);
            let mut versions = self.versions().await?;
            versions.retain(|version| version.starts_with(&prefix));

            return Ok(versions);
        }
        let metadata = self
            .maven
            .metadata(NEOFORGE_GROUP, FORGE_NAMED_ARTIFACT)
            .await?;
        let prefix = format!("{minecraft}-");

        Ok(metadata
            .versions
            .iter()
            .filter_map(|version| Some(version.strip_prefix(&prefix)?.to_owned()))
            .collect())
    }
}

/// NeoForge versions drop Minecraft's leading `1.` and add a build number: 1.21.1 is
/// `21.1.N` and 1.21 is `21.0.N`. Year-based releases keep the whole version and pad a
/// missing patch with zero: 26.2 is `26.2.0.N` and 26.1.2 is `26.1.2.N`.
pub fn neoforge_version_prefix(minecraft: &str) -> String {
    match minecraft.split('.').collect::<Vec<_>>().as_slice() {
        ["1", minor] => format!("{minor}.0."),
        ["1", minor, patch] => format!("{minor}.{patch}."),
        [year, drop] => format!("{year}.{drop}.0."),
        _ => format!("{minecraft}."),
    }
}
