use reqwest::StatusCode;
use reqwest_middleware::ClientWithMiddleware;
use serde::{de::DeserializeOwned, Deserialize, Serialize};

use crate::{read_json, ApiError};

pub const CURSEFORGE_API: &str = "https://api.curseforge.com/v1";

const API_KEY_HEADER: &str = "x-api-key";
const FILES_PER_REQUEST: usize = 50;
const MINECRAFT_GAME_ID: &str = "432";

/// The `classId` of a project in the Mods section, as opposed to Resource Packs, Bukkit
/// Plugins and so on.
pub const MODS_CLASS: u64 = 6;
pub const BUKKIT_PLUGINS_CLASS: u64 = 5;
pub const MODPACKS_CLASS: u64 = 4471;

// CurseForge names mod loaders by number.
pub fn mod_loader_type(loader: &str) -> Option<u8> {
    match loader {
        "forge" => Some(1),
        "fabric" => Some(4),
        "quilt" => Some(5),
        "neoforge" => Some(6),
        _ => None,
    }
}

// CurseForge names hash algorithms by number: 1 is sha1, 2 is md5.
const SHA1_ALGORITHM: u8 = 1;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurseForgeFile {
    pub id: u64,
    #[serde(default)]
    pub mod_id: u64,
    pub file_name: String,
    pub file_length: u64,
    /// Absent when the author does not allow downloads outside CurseForge.
    pub download_url: Option<String>,
    #[serde(default)]
    pub hashes: Vec<CurseForgeHash>,
    /// 1 is a release, 2 a beta and 3 an alpha.
    #[serde(default)]
    pub release_type: u8,
    /// Minecraft versions and, for mods, loader names such as `NeoForge`.
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub file_date: String,
    #[serde(default)]
    pub dependencies: Vec<CurseForgeDependency>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurseForgeDependency {
    pub mod_id: u64,
    /// 1 and 6 are included, 2 optional, 3 required, 4 a tool and 5 incompatible.
    pub relation_type: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurseForgeMod {
    pub id: u64,
    pub slug: String,
    pub name: String,
    pub class_id: Option<u64>,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub download_count: f64,
    #[serde(default)]
    pub authors: Vec<CurseForgeAuthor>,
    pub logo: Option<CurseForgeImage>,
    #[serde(default)]
    pub screenshots: Vec<CurseForgeImage>,
    #[serde(default)]
    pub categories: Vec<CurseForgeCategory>,
    pub links: Option<CurseForgeLinks>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CurseForgeAuthor {
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CurseForgeCategory {
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurseForgeImage {
    pub url: String,
    pub thumbnail_url: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurseForgeLinks {
    pub website_url: Option<String>,
    pub wiki_url: Option<String>,
    pub issues_url: Option<String>,
    pub source_url: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurseForgeProject {
    pub id: u64,
    pub slug: String,
    pub name: Option<String>,
    pub class_id: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurseForgeSearchHit {
    pub id: u64,
    pub slug: String,
    pub name: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub download_count: f64,
    pub logo: Option<CurseForgeImage>,
}

#[derive(Clone, Debug, Default)]
pub struct CurseForgeSearch<'a> {
    pub text: &'a str,
    pub slug: Option<&'a str>,
    pub class_id: u64,
    pub game_version: Option<&'a str>,
    pub mod_loader_type: Option<u8>,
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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ModsRequest<'a> {
    mod_ids: &'a [u64],
}

#[derive(Deserialize)]
struct Data<T> {
    data: T,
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
            let found: Vec<CurseForgeFile> = self.post(&url, &FilesRequest { file_ids }).await?;
            files.extend(found);
        }

        Ok(files)
    }

    pub async fn mods(&self, ids: &[u64]) -> Result<Vec<CurseForgeMod>, ApiError> {
        let url = format!("{}/mods", self.base_url);
        let mut mods = Vec::with_capacity(ids.len());

        for mod_ids in ids.chunks(FILES_PER_REQUEST) {
            let found: Vec<CurseForgeMod> = self.post(&url, &ModsRequest { mod_ids }).await?;
            mods.extend(found);
        }

        Ok(mods)
    }

    pub async fn mod_by_id(&self, id: u64) -> Result<Option<CurseForgeMod>, ApiError> {
        let url = format!("{}/mods/{id}", self.base_url);

        self.get(&url, &[]).await
    }

    pub async fn mods_with_slug(&self, slug: &str) -> Result<Vec<CurseForgeMod>, ApiError> {
        let url = format!("{}/mods/search", self.base_url);
        let found = self
            .get(&url, &[("gameId", MINECRAFT_GAME_ID), ("slug", slug)])
            .await?;

        Ok(found.unwrap_or_default())
    }

    /// HTML.
    pub async fn description(&self, project: u64) -> Result<Option<String>, ApiError> {
        let url = format!("{}/mods/{project}/description", self.base_url);

        self.get(&url, &[]).await
    }

    /// HTML.
    pub async fn changelog(&self, project: u64, file: u64) -> Result<Option<String>, ApiError> {
        let url = format!("{}/mods/{project}/files/{file}/changelog", self.base_url);

        self.get(&url, &[]).await
    }

    /// One page of 50, the latest first.
    pub async fn latest_files(
        &self,
        project: u64,
        game_version: Option<&str>,
        mod_loader_type: Option<u8>,
    ) -> Result<Vec<CurseForgeFile>, ApiError> {
        let url = format!("{}/mods/{project}/files", self.base_url);
        let loader = mod_loader_type.map(|loader| loader.to_string());
        let mut query = vec![("pageSize", "50")];
        query.extend(game_version.map(|version| ("gameVersion", version)));
        query.extend(loader.as_deref().map(|loader| ("modLoaderType", loader)));
        let found = self.get(&url, &query).await?;

        Ok(found.unwrap_or_default())
    }

    pub async fn projects_with_slug(&self, slug: &str) -> Result<Vec<CurseForgeProject>, ApiError> {
        let url = format!("{}/mods/search", self.base_url);
        let found = self
            .get(&url, &[("gameId", MINECRAFT_GAME_ID), ("slug", slug)])
            .await?;

        Ok(found.unwrap_or_default())
    }

    /// The most popular first.
    pub async fn search(
        &self,
        search: &CurseForgeSearch<'_>,
        limit: u32,
    ) -> Result<Vec<CurseForgeSearchHit>, ApiError> {
        let url = format!("{}/mods/search", self.base_url);
        let (class_id, limit) = (search.class_id.to_string(), limit.to_string());
        let loader = search.mod_loader_type.map(|loader| loader.to_string());
        // sortField 2 is popularity.
        let mut query = vec![
            ("gameId", MINECRAFT_GAME_ID),
            ("classId", &class_id),
            ("pageSize", &limit),
            ("sortField", "2"),
            ("sortOrder", "desc"),
        ];
        query.extend(search.game_version.map(|version| ("gameVersion", version)));
        query.extend(loader.as_deref().map(|loader| ("modLoaderType", loader)));
        query.extend(search.slug.map(|slug| ("slug", slug)));
        if !search.text.is_empty() {
            query.push(("searchFilter", search.text));
        }
        let found = self.get(&url, &query).await?;

        Ok(found.unwrap_or_default())
    }

    pub async fn project(&self, id: u64) -> Result<Option<CurseForgeProject>, ApiError> {
        let url = format!("{}/mods/{id}", self.base_url);

        self.get(&url, &[]).await
    }

    pub async fn file(&self, project: u64, file: u64) -> Result<Option<CurseForgeFile>, ApiError> {
        let url = format!("{}/mods/{project}/files/{file}", self.base_url);

        self.get(&url, &[]).await
    }

    /// One page, which is 50 files at most.
    pub async fn files(
        &self,
        project: u64,
        game_version: &str,
    ) -> Result<Vec<CurseForgeFile>, ApiError> {
        let url = format!("{}/mods/{project}/files", self.base_url);
        let found = self
            .get(&url, &[("gameVersion", game_version), ("pageSize", "50")])
            .await?;

        Ok(found.unwrap_or_default())
    }

    async fn post<T: DeserializeOwned>(
        &self,
        url: &str,
        body: &impl Serialize,
    ) -> Result<T, ApiError> {
        let response = self
            .http
            .post(url)
            .header(API_KEY_HEADER, &self.api_key)
            .json(body)
            .send()
            .await
            .and_then(|response| Ok(response.error_for_status()?))
            .map_err(|source| ApiError::Request {
                url: url.to_owned(),
                source,
            })?;
        let found: Data<T> = read_json(response, url).await?;

        Ok(found.data)
    }

    async fn get<T: DeserializeOwned>(
        &self,
        url: &str,
        query: &[(&str, &str)],
    ) -> Result<Option<T>, ApiError> {
        let failed = |source| ApiError::Request {
            url: url.to_owned(),
            source,
        };
        let response = self
            .http
            .get(url)
            .query(query)
            .header(API_KEY_HEADER, &self.api_key)
            .send()
            .await
            .map_err(failed)?;

        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }

        let response = response
            .error_for_status()
            .map_err(|source| failed(source.into()))?;
        let found: Data<T> = read_json(response, url).await?;

        Ok(Some(found.data))
    }
}
