use reqwest_middleware::ClientWithMiddleware;
use serde::{Deserialize, Serialize};

use crate::{read_json, ApiError};

pub const CURSEFORGE_API: &str = "https://api.curseforge.com/v1";

const API_KEY_HEADER: &str = "x-api-key";
const FILES_PER_REQUEST: usize = 50;

// CurseForge names hash algorithms by number: 1 is sha1, 2 is md5.
const SHA1_ALGORITHM: u8 = 1;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurseForgeFile {
    pub id: u64,
    pub file_name: String,
    pub file_length: u64,
    /// Absent when the author does not allow downloads outside CurseForge.
    pub download_url: Option<String>,
    #[serde(default)]
    pub hashes: Vec<CurseForgeHash>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CurseForgeHash {
    pub value: String,
    pub algo: u8,
}

impl CurseForgeFile {
    pub fn sha1(&self) -> Option<&str> {
        self.hashes
            .iter()
            .find(|hash| hash.algo == SHA1_ALGORITHM)
            .map(|hash| hash.value.as_str())
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FilesRequest<'a> {
    file_ids: &'a [u64],
}

#[derive(Deserialize)]
struct FilesResponse {
    data: Vec<CurseForgeFile>,
}

pub struct CurseForgeClient {
    http: ClientWithMiddleware,
    base_url: String,
    api_key: String,
}

impl CurseForgeClient {
    /// Give it a client without an HTTP cache, so the key is never written to disk.
    pub fn new(http: ClientWithMiddleware, api_key: impl Into<String>) -> Self {
        Self::with_base_url(http, CURSEFORGE_API, api_key)
    }

    pub fn with_base_url(
        http: ClientWithMiddleware,
        base_url: impl Into<String>,
        api_key: impl Into<String>,
    ) -> Self {
        Self {
            http,
            base_url: base_url.into(),
            api_key: api_key.into(),
        }
    }

    pub async fn files_by_id(&self, ids: &[u64]) -> Result<Vec<CurseForgeFile>, ApiError> {
        let url = format!("{}/mods/files", self.base_url);
        let mut files = Vec::with_capacity(ids.len());

        for file_ids in ids.chunks(FILES_PER_REQUEST) {
            let response = self
                .http
                .post(&url)
                .header(API_KEY_HEADER, &self.api_key)
                .json(&FilesRequest { file_ids })
                .send()
                .await
                .and_then(|response| Ok(response.error_for_status()?))
                .map_err(|source| ApiError::Request {
                    url: url.clone(),
                    source,
                })?;
            let found: FilesResponse = read_json(response, &url).await?;
            files.extend(found.data);
        }

        Ok(files)
    }
}
