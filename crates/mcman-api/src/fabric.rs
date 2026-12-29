use mcman_io::checksum::{ChecksumAlgorithm, Checksums, ChecksumsError};
use percent_encoding::utf8_percent_encode;
use reqwest::Method;
use serde::{Deserialize, Serialize};

use crate::{maven::MavenCoordinate, service::Call, ApiError, PATH_SEGMENT};

pub const FABRIC_META: &str = "https://meta.fabricmc.net";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FabricLoaderVersion {
    pub version: String,
    #[serde(default)]
    pub stable: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FabricInstallerVersion {
    pub version: String,
    #[serde(default)]
    pub stable: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct FabricProfile {
    pub id: String,
    pub libraries: Vec<FabricLibrary>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FabricLibrary {
    pub name: MavenCoordinate,
    pub url: String,
    pub size: Option<u64>,
    pub sha1: Option<String>,
    pub sha256: Option<String>,
    pub sha512: Option<String>,
}

impl FabricLibrary {
    pub fn checksums(&self) -> Result<Option<Checksums>, ChecksumsError> {
        let listed = [
            (ChecksumAlgorithm::Sha1, &self.sha1),
            (ChecksumAlgorithm::Sha256, &self.sha256),
            (ChecksumAlgorithm::Sha512, &self.sha512),
        ];
        let mut checksums: Option<Checksums> = None;

        for (algorithm, digest) in listed {
            let Some(digest) = digest else { continue };

            match &mut checksums {
                Some(checksums) => checksums.insert(algorithm, digest.clone())?,
                None => checksums = Some(Checksums::new(algorithm, digest.clone())?),
            }
        }

        Ok(checksums)
    }
}

pub struct FabricProfileDocument {
    pub json: serde_json::Value,
    pub profile: FabricProfile,
}

client_of!(FabricMetaClient, FABRIC_META);

impl FabricMetaClient {
    /// Latest first.
    pub async fn loader_versions(&self) -> Result<Vec<FabricLoaderVersion>, ApiError> {
        self.service.get("v2/versions/loader").json().await
    }

    /// Latest first.
    pub async fn installer_versions(&self) -> Result<Vec<FabricInstallerVersion>, ApiError> {
        self.service.get("v2/versions/installer").json().await
    }

    pub fn server_launcher_url(
        &self,
        game_version: &str,
        loader_version: &str,
        installer_version: &str,
    ) -> String {
        self.service.url(format!(
            "v2/versions/loader/{}/{}/{}/server/jar",
            utf8_percent_encode(game_version, PATH_SEGMENT),
            utf8_percent_encode(loader_version, PATH_SEGMENT),
            utf8_percent_encode(installer_version, PATH_SEGMENT),
        ))
    }

    pub async fn client_profile_document(
        &self,
        game_version: &str,
        loader_version: &str,
    ) -> Result<FabricProfileDocument, ApiError> {
        let url = self.profile_url(game_version, loader_version, "profile");
        let text = Call::new(&self.service.http, Method::GET, &url)
            .text()
            .await?;
        let invalid = |source| ApiError::InvalidJson {
            url: url.clone(),
            source,
        };
        let json: serde_json::Value = serde_json::from_str(&text).map_err(invalid)?;
        let profile = FabricProfile::deserialize(&json).map_err(invalid)?;

        Ok(FabricProfileDocument { json, profile })
    }

    fn profile_url(&self, game_version: &str, loader_version: &str, kind: &str) -> String {
        self.service.url(format!(
            "v2/versions/loader/{}/{}/{kind}/json",
            utf8_percent_encode(game_version, PATH_SEGMENT),
            utf8_percent_encode(loader_version, PATH_SEGMENT),
        ))
    }
}
