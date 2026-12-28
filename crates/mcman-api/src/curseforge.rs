use mcman_types::ModLoader;
use num_enum::{FromPrimitive, IntoPrimitive};
use reqwest_middleware::ClientWithMiddleware;
use serde::{de::DeserializeOwned, Deserialize, Serialize, Serializer};

use crate::{read_json, send_if_found, send_successfully, ApiError};

pub const CURSEFORGE_API: &str = "https://api.curseforge.com/v1";

const API_KEY_HEADER: &str = "x-api-key";
const FILES_PER_REQUEST: usize = 50;
const MINECRAFT_GAME_ID: &str = "432";

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, FromPrimitive, IntoPrimitive,
)]
#[serde(from = "u64", into = "u64")]
#[repr(u64)]
pub enum CurseForgeClass {
    BukkitPlugins = 5,
    Mods = 6,
    ResourcePacks = 12,
    Modpacks = 4471,
    ShaderPacks = 6552,
    DataPacks = 6945,
    #[num_enum(catch_all)]
    Unknown(u64),
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, FromPrimitive, IntoPrimitive,
)]
#[serde(from = "u8", into = "u8")]
#[repr(u8)]
pub enum CurseForgeReleaseType {
    Release = 1,
    Beta = 2,
    Alpha = 3,
    #[num_enum(catch_all)]
    Unknown(u8),
}

impl Default for CurseForgeReleaseType {
    fn default() -> Self {
        Self::Unknown(0)
    }
}

impl CurseForgeReleaseType {
    pub(crate) fn serialize_as_upload_name<S: Serializer>(
        &self,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match self {
            Self::Release => serializer.serialize_str("release"),
            Self::Beta => serializer.serialize_str("beta"),
            Self::Alpha => serializer.serialize_str("alpha"),
            Self::Unknown(number) => Err(serde::ser::Error::custom(format!(
                "release type {number} has no name to upload as"
            ))),
        }
    }
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, FromPrimitive, IntoPrimitive,
)]
#[serde(from = "u8", into = "u8")]
#[repr(u8)]
pub enum CurseForgeRelation {
    Embedded = 1,
    Optional = 2,
    Required = 3,
    Tool = 4,
    Incompatible = 5,
    Include = 6,
    #[num_enum(catch_all)]
    Unknown(u8),
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, FromPrimitive, IntoPrimitive,
)]
#[serde(from = "u8", into = "u8")]
#[repr(u8)]
pub enum CurseForgeHashAlgorithm {
    Sha1 = 1,
    Md5 = 2,
    #[num_enum(catch_all)]
    Unknown(u8),
}

// CurseForge names mod loaders by number.
fn mod_loader_number(loader: ModLoader) -> &'static str {
    match loader {
        ModLoader::Forge => "1",
        ModLoader::Fabric => "4",
        ModLoader::Quilt => "5",
        ModLoader::NeoForge => "6",
    }
}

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
    #[serde(default)]
    pub release_type: CurseForgeReleaseType,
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
    pub relation_type: CurseForgeRelation,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurseForgeMod {
    pub id: u64,
    pub slug: String,
    #[serde(default)]
    pub name: String,
    pub class_id: Option<CurseForgeClass>,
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

#[derive(Clone, Debug)]
pub struct CurseForgeSearch<'a> {
    pub text: &'a str,
    pub slug: Option<&'a str>,
    pub class_id: CurseForgeClass,
    pub game_version: Option<&'a str>,
    pub mod_loader_type: Option<ModLoader>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CurseForgeHash {
    pub value: String,
    pub algo: CurseForgeHashAlgorithm,
}

impl CurseForgeMod {
    pub fn page_url(&self) -> String {
        let written = self
            .links
            .as_ref()
            .and_then(|links| links.website_url.clone());

        written.unwrap_or_else(|| {
            format!("https://www.curseforge.com/minecraft/mc-mods/{}", self.slug)
        })
    }

    pub fn icon_url(&self) -> Option<&str> {
        let logo = self.logo.as_ref()?;

        Some(logo.thumbnail_url.as_deref().unwrap_or(&logo.url))
    }
}

impl CurseForgeFile {
    pub fn name(&self) -> &str {
        if self.display_name.is_empty() {
            &self.file_name
        } else {
            &self.display_name
        }
    }

    pub fn sha1(&self) -> Option<&str> {
        self.hashes
            .iter()
            .find(|hash| hash.algo == CurseForgeHashAlgorithm::Sha1)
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

    pub async fn mod_by_id_or_slug(
        &self,
        id_or_slug: &str,
    ) -> Result<Option<CurseForgeMod>, ApiError> {
        match id_or_slug.parse() {
            Ok(id) => self.mod_by_id(id).await,
            Err(_) => self.mod_with_slug(id_or_slug).await,
        }
    }

    /// A slug is only unique within a section, so this takes the one in Mods first.
    pub async fn mod_with_slug(&self, slug: &str) -> Result<Option<CurseForgeMod>, ApiError> {
        let url = format!("{}/mods/search", self.base_url);
        let mut found: Vec<CurseForgeMod> = self
            .get(&url, &[("gameId", MINECRAFT_GAME_ID), ("slug", slug)])
            .await?
            .unwrap_or_default();
        found.retain(|found| found.slug == slug);
        found.sort_by_key(|found| found.class_id != Some(CurseForgeClass::Mods));

        Ok(found.into_iter().next())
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
        mod_loader_type: Option<ModLoader>,
    ) -> Result<Vec<CurseForgeFile>, ApiError> {
        let url = format!("{}/mods/{project}/files", self.base_url);
        let loader = mod_loader_type.map(mod_loader_number);
        let mut query = vec![("pageSize", "50")];
        query.extend(game_version.map(|version| ("gameVersion", version)));
        query.extend(loader.map(|loader| ("modLoaderType", loader)));
        let found = self.get(&url, &query).await?;

        Ok(found.unwrap_or_default())
    }

    /// The most popular first.
    pub async fn search(
        &self,
        search: &CurseForgeSearch<'_>,
        limit: u32,
    ) -> Result<Vec<CurseForgeMod>, ApiError> {
        let url = format!("{}/mods/search", self.base_url);
        let class_id = u64::from(search.class_id).to_string();
        let limit = limit.to_string();
        let loader = search.mod_loader_type.map(mod_loader_number);
        // sortField 2 is popularity.
        let mut query = vec![
            ("gameId", MINECRAFT_GAME_ID),
            ("classId", &class_id),
            ("pageSize", &limit),
            ("sortField", "2"),
            ("sortOrder", "desc"),
        ];
        query.extend(search.game_version.map(|version| ("gameVersion", version)));
        query.extend(loader.map(|loader| ("modLoaderType", loader)));
        query.extend(search.slug.map(|slug| ("slug", slug)));
        if !search.text.is_empty() {
            query.push(("searchFilter", search.text));
        }
        let found = self.get(&url, &query).await?;

        Ok(found.unwrap_or_default())
    }

    pub async fn file(&self, project: u64, file: u64) -> Result<Option<CurseForgeFile>, ApiError> {
        let url = format!("{}/mods/{project}/files/{file}", self.base_url);

        self.get(&url, &[]).await
    }

    async fn post<T: DeserializeOwned>(
        &self,
        url: &str,
        body: &impl Serialize,
    ) -> Result<T, ApiError> {
        let request = self
            .http
            .post(url)
            .header(API_KEY_HEADER, &self.api_key)
            .json(body);
        let found: Data<T> = read_json(send_successfully(request, url).await?, url).await?;

        Ok(found.data)
    }

    async fn get<T: DeserializeOwned>(
        &self,
        url: &str,
        query: &[(&str, &str)],
    ) -> Result<Option<T>, ApiError> {
        let request = self
            .http
            .get(url)
            .query(query)
            .header(API_KEY_HEADER, &self.api_key);
        let Some(response) = send_if_found(request, url).await? else {
            return Ok(None);
        };
        let found: Data<T> = read_json(response, url).await?;

        Ok(Some(found.data))
    }
}
