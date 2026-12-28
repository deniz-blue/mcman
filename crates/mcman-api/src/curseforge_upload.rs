use reqwest::{
    multipart::{Form, Part},
    Body,
};
use reqwest_middleware::ClientWithMiddleware;
use serde::{de::DeserializeOwned, Deserialize, Serialize};

use crate::{accepted, curseforge::CurseForgeReleaseType, read_json, send, ApiError};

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
struct Metadata<'a> {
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
    http: ClientWithMiddleware,
    base_url: String,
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
            http,
            base_url: base_url.into(),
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
        let url = format!("{}/api/projects/{project}/upload-file", self.base_url);
        let metadata = serde_json::to_string(&Metadata {
            file,
            changelog_type: ChangelogType::Markdown,
        })
        .expect("a file's details are always valid JSON");
        let form = Form::new().text("metadata", metadata).part(
            "file",
            Part::stream_with_length(upload.contents, upload.length).file_name(upload.file_name),
        );
        let request = self.http.post(&url).header(TOKEN_HEADER, &self.token);
        let response = send(request.multipart(form), &url).await?;
        let response = accepted(response, &url, &self.token).await?;

        Ok(read_json::<Uploaded>(response, &url).await?.id)
    }

    async fn get<T: DeserializeOwned>(&self, what: &str) -> Result<T, ApiError> {
        let url = format!("{}/api/game/{what}", self.base_url);
        let request = self.http.get(&url).header(TOKEN_HEADER, &self.token);
        let response = accepted(send(request, &url).await?, &url, &self.token).await?;

        read_json(response, &url).await
    }
}
