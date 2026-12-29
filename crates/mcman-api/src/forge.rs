use std::collections::BTreeMap;

use reqwest_middleware::ClientWithMiddleware;
use serde::{Deserialize, Serialize};

use crate::{
    maven::{MavenClient, MavenCoordinate, PublishedFile},
    ApiError,
};

pub const FORGE_FILES: &str = "https://files.minecraftforge.net";
pub const FORGE_MAVEN: &str = "https://maven.minecraftforge.net";
const FORGE_GROUP: &str = "net.minecraftforge";
const FORGE_ARTIFACT: &str = "forge";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ForgePromotions {
    pub promos: BTreeMap<String, String>,
}

impl ForgePromotions {
    pub fn latest_for(&self, minecraft: &str) -> Option<&str> {
        self.promos
            .get(&format!("{minecraft}-latest"))
            .map(String::as_str)
    }
}

client_of!(ForgeClient, FORGE_FILES);

impl ForgeClient {
    pub async fn promotions(&self) -> Result<ForgePromotions, ApiError> {
        self.service
            .get("net/minecraftforge/forge/promotions_slim.json")
            .json()
            .await
    }
}

pub struct ForgeMavenClient {
    maven: MavenClient,
}

impl ForgeMavenClient {
    pub fn with_base_url(http: ClientWithMiddleware, base_url: impl Into<String>) -> Self {
        Self {
            maven: MavenClient::new(http, base_url),
        }
    }

    pub async fn published_installer(
        &self,
        minecraft: &str,
        version: &str,
    ) -> Result<Option<PublishedFile>, ApiError> {
        let listed = self.maven.metadata(FORGE_GROUP, FORGE_ARTIFACT).await?;
        let Some(maven_version) = maven_version_of(&listed.versions, minecraft, version) else {
            return Ok(None);
        };
        let installer = MavenCoordinate {
            group: FORGE_GROUP.to_owned(),
            artifact: FORGE_ARTIFACT.to_owned(),
            version: maven_version.to_owned(),
            classifier: Some("installer".to_owned()),
            extension: None,
        };

        self.maven.published(&installer).await
    }
}

// Forge ends some old versions with the branch it built them from, usually Minecraft's version
// again: `1.7.10-10.13.4.1614-1.7.10`.
fn maven_version_of<'v>(listed: &'v [String], minecraft: &str, version: &str) -> Option<&'v str> {
    let wanted = format!("{minecraft}-{version}");
    let branched = format!("{wanted}-");

    listed
        .iter()
        .find(|listed| **listed == wanted)
        .or_else(|| listed.iter().find(|listed| listed.starts_with(&branched)))
        .map(String::as_str)
}
