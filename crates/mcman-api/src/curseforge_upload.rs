use reqwest::{
    multipart::{Form, Part},
    Body,
};
use reqwest_middleware::ClientWithMiddleware;
use serde::{de::DeserializeOwned, Deserialize, Serialize};

use crate::{curseforge::CurseForgeReleaseType, service::Service, ApiError};

// The upload API takes its own token and lives on the game's site, apart from the core API.
pub const CURSEFORGE_UPLOAD_API: &str = "https://minecraft.curseforge.com";

const TOKEN_HEADER: &str = "X-Api-Token";

#[derive(Clone, Debug, Deserialize)]
pub struct CurseForgeUploadVersion {
    pub id: u64,
    #[serde(rename = "gameVersionTypeID")]
    pub type_id: u64,
    pub name: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CurseForgeUploadVersionType {
    pub id: u64,
    pub slug: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurseForgeNewFile {
    pub display_name: String,
    pub changelog: String,
    #[serde(serialize_with = "CurseForgeReleaseType::serialize_as_upload_name")]
    pub release_type: CurseForgeReleaseType,
    pub game_versions: Vec<u64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UploadMetadata<'a> {
    #[serde(flatten)]
    file: &'a CurseForgeNewFile,
    changelog_type: ChangelogType,
}

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum ChangelogType {
    Markdown,
}

#[derive(Deserialize)]
struct Uploaded {
    id: u64,
}

pub struct FileUpload {
    pub file_name: String,
    pub contents: Body,
    pub length: u64,
}

pub struct CurseForgeUploadClient {
    service: Service,
    token: String,
}

impl CurseForgeUploadClient {
    /// Give it a client without an HTTP cache, so the token is never written to disk.
    pub fn with_base_url(
        http: ClientWithMiddleware,
        base_url: impl Into<String>,
        token: impl Into<String>,
    ) -> Self {
        Self {
            service: Service::new(http, base_url),
            token: token.into(),
        }
    }

    pub async fn game_versions(&self) -> Result<Vec<CurseForgeUploadVersion>, ApiError> {
        self.get("versions").await
    }

    pub async fn game_version_types(&self) -> Result<Vec<CurseForgeUploadVersionType>, ApiError> {
        self.get("version-types").await
    }

    pub async fn upload_file(
        &self,
        project: u64,
        file: &CurseForgeNewFile,
        upload: FileUpload,
    ) -> Result<u64, ApiError> {
        let metadata = serde_json::to_string(&UploadMetadata {
            file,
            changelog_type: ChangelogType::Markdown,
        })
        .expect("a file's details are always valid JSON");
        let form = Form::new().text("metadata", metadata).part(
            "file",
            Part::stream_with_length(upload.contents, upload.length).file_name(upload.file_name),
        );
        let uploaded: Uploaded = self
            .service
            .post(format!("api/projects/{project}/upload-file"))
            .with(|request| request.header(TOKEN_HEADER, &self.token).multipart(form))
            .send()
            .await?
            .accepted(&self.token)
            .await?
            .json()
            .await?;

        Ok(uploaded.id)
    }

    async fn get<T: DeserializeOwned>(&self, what: &str) -> Result<T, ApiError> {
        self.service
            .get(format!("api/game/{what}"))
            .with(|request| request.header(TOKEN_HEADER, &self.token))
            .send()
            .await?
            .accepted(&self.token)
            .await?
            .json()
            .await
    }
}
