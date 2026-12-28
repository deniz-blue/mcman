use std::path::Path;

use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums, ChecksumsError},
    download::FileDownload,
};
use percent_encoding::utf8_percent_encode;
use reqwest_middleware::ClientWithMiddleware;
use serde::{Deserialize, Serialize};

use crate::{
    get_json, get_text,
    maven::{MavenClient, MavenCoordinate},
    mojang::MojangVersionType,
    ApiError, NO_QUERY, PATH_SEGMENT,
};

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

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FabricProfile {
    pub id: String,
    pub inherits_from: String,
    pub main_class: String,
    #[serde(rename = "type")]
    pub kind: MojangVersionType,
    pub release_time: String,
    pub time: String,
    pub arguments: FabricArguments,
    pub libraries: Vec<FabricLibrary>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FabricArguments {
    #[serde(default)]
    pub game: Vec<String>,
    #[serde(default)]
    pub jvm: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FabricLibrary {
    pub name: MavenCoordinate,
    pub url: String,
    pub size: Option<u64>,
    pub md5: Option<String>,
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

pub struct FabricMetaClient {
    http: ClientWithMiddleware,
    base_url: String,
}

impl FabricMetaClient {
    pub fn new(http: ClientWithMiddleware) -> Self {
        Self::with_base_url(http, FABRIC_META)
    }

    pub fn with_base_url(http: ClientWithMiddleware, base_url: impl Into<String>) -> Self {
        Self {
            http,
            base_url: base_url.into(),
        }
    }

    /// Latest first.
    pub async fn loader_versions(&self) -> Result<Vec<FabricLoaderVersion>, ApiError> {
        let url = format!("{}/v2/versions/loader", self.base_url);
        get_json(&self.http, &url, NO_QUERY).await
    }

    /// Latest first.
    pub async fn installer_versions(&self) -> Result<Vec<FabricInstallerVersion>, ApiError> {
        let url = format!("{}/v2/versions/installer", self.base_url);
        get_json(&self.http, &url, NO_QUERY).await
    }

    pub fn server_launcher_url(
        &self,
        game_version: &str,
        loader_version: &str,
        installer_version: &str,
    ) -> String {
        format!(
            "{}/v2/versions/loader/{}/{}/{}/server/jar",
            self.base_url,
            utf8_percent_encode(game_version, PATH_SEGMENT),
            utf8_percent_encode(loader_version, PATH_SEGMENT),
            utf8_percent_encode(installer_version, PATH_SEGMENT),
        )
    }

    pub async fn client_profile(
        &self,
        game_version: &str,
        loader_version: &str,
    ) -> Result<FabricProfile, ApiError> {
        self.profile(game_version, loader_version, "profile").await
    }

    pub async fn client_profile_document(
        &self,
        game_version: &str,
        loader_version: &str,
    ) -> Result<FabricProfileDocument, ApiError> {
        let url = self.profile_url(game_version, loader_version, "profile");
        let text = get_text(&self.http, &url).await?;
        let invalid = |source| ApiError::InvalidJson {
            url: url.clone(),
            source,
        };
        let json: serde_json::Value = serde_json::from_str(&text).map_err(invalid)?;
        let profile = FabricProfile::deserialize(&json).map_err(invalid)?;

        Ok(FabricProfileDocument { json, profile })
    }

    pub async fn server_profile(
        &self,
        game_version: &str,
        loader_version: &str,
    ) -> Result<FabricProfile, ApiError> {
        self.profile(game_version, loader_version, "server").await
    }

    pub async fn download_library(
        &self,
        library: &FabricLibrary,
        destination: &Path,
    ) -> Result<FileDownload, ApiError> {
        let maven = MavenClient::new(self.http.clone(), &library.url);
        let listed = library
            .checksums()
            .map_err(|source| ApiError::InvalidChecksum {
                url: maven.artifact_url(&library.name),
                source,
            })?;

        match listed {
            Some(checksums) => {
                maven
                    .download_expecting(&library.name, destination, library.size, &checksums)
                    .await
            }
            None => maven.download(&library.name, destination).await,
        }
    }

    async fn profile(
        &self,
        game_version: &str,
        loader_version: &str,
        kind: &str,
    ) -> Result<FabricProfile, ApiError> {
        let url = self.profile_url(game_version, loader_version, kind);
        get_json(&self.http, &url, NO_QUERY).await
    }

    fn profile_url(&self, game_version: &str, loader_version: &str, kind: &str) -> String {
        format!(
            "{}/v2/versions/loader/{}/{}/{kind}/json",
            self.base_url,
            utf8_percent_encode(game_version, PATH_SEGMENT),
            utf8_percent_encode(loader_version, PATH_SEGMENT),
        )
    }
}
