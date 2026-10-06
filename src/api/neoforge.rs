use reqwest_middleware::ClientWithMiddleware;

use crate::api::{
    maven::{MavenClient, MavenMetadata},
    ApiError,
};

pub const NEOFORGE_MAVEN: &str = "https://maven.neoforged.net/releases";
const NEOFORGE_GROUP: &str = "net.neoforged";
const NEOFORGE_ARTIFACT: &str = "neoforge";

pub struct NeoForgeClient {
    maven: MavenClient,
}

impl NeoForgeClient {
    pub fn new(http: ClientWithMiddleware) -> Self {
        Self::with_base_url(http, NEOFORGE_MAVEN)
    }

    pub fn with_base_url(http: ClientWithMiddleware, base_url: impl Into<String>) -> Self {
        Self {
            maven: MavenClient::new(http, base_url),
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

    pub async fn versions(&self) -> Result<Vec<String>, ApiError> {
        Ok(self.metadata().await?.versions)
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
