use std::sync::Arc;

use mcman_api::{
    buildtools::SPIGOT_HUB,
    curseforge::{CurseForgeClient, CURSEFORGE_API},
    curseforge_upload::CURSEFORGE_UPLOAD_API,
    fabric::FABRIC_META,
    forge::{FORGE_FILES, FORGE_MAVEN},
    github::{GitHubClient, GITHUB_API},
    hangar::{HangarClient, HANGAR_API},
    modrinth::{ModrinthClient, MODRINTH_API},
    mojang::MOJANG_PISTON_META,
    neoforge::NEOFORGE_MAVEN,
    papermc::FILL_API,
    spiget::{SpigetClient, SPIGET_API},
};
use mcman_io::{
    http::{create_base_http_client, create_cached_http_client, create_publishing_http_client},
    request_limit::RequestLimit,
};
use mcman_store::Store;
use reqwest_middleware::ClientWithMiddleware;

use crate::resolve::{
    curseforge_projects::CurseForgeProjects, modrinth_projects::ModrinthProjects,
    modrinth_versions::ModrinthVersions,
};

pub const CONCURRENCY: usize = 8;
pub const REQUESTS_IN_FLIGHT: usize = 8;

const MAVEN_CENTRAL: &str = "https://repo.maven.apache.org/maven2";

#[derive(Clone, Default)]
pub struct Credentials {
    pub curseforge_api_key: Option<String>,
    pub github_token: Option<String>,
    pub ftp_password: Option<String>,
    pub modrinth_token: Option<String>,
    pub curseforge_upload_token: Option<String>,
}

#[derive(Clone)]
pub struct ApiUrls {
    pub curseforge: String,
    pub curseforge_upload: String,
    pub fabric_meta: String,
    pub forge_files: String,
    pub forge_maven: String,
    pub github: String,
    pub hangar: String,
    pub maven_central: String,
    pub modrinth: String,
    pub mojang_meta: String,
    pub neoforge_maven: String,
    pub papermc: String,
    pub spiget: String,
    pub buildtools: String,
}

impl Default for ApiUrls {
    fn default() -> Self {
        Self {
            curseforge: CURSEFORGE_API.to_owned(),
            curseforge_upload: CURSEFORGE_UPLOAD_API.to_owned(),
            fabric_meta: FABRIC_META.to_owned(),
            forge_files: FORGE_FILES.to_owned(),
            forge_maven: FORGE_MAVEN.to_owned(),
            github: GITHUB_API.to_owned(),
            hangar: HANGAR_API.to_owned(),
            maven_central: MAVEN_CENTRAL.to_owned(),
            modrinth: MODRINTH_API.to_owned(),
            mojang_meta: MOJANG_PISTON_META.to_owned(),
            neoforge_maven: NEOFORGE_MAVEN.to_owned(),
            papermc: FILL_API.to_owned(),
            spiget: SPIGET_API.to_owned(),
            buildtools: SPIGOT_HUB.to_owned(),
        }
    }
}

#[derive(Clone)]
pub struct AppContext {
    pub store: Arc<Store>,
    pub http: ClientWithMiddleware,
    pub cached_http: ClientWithMiddleware,
    pub publishing_http: ClientWithMiddleware,
    pub modrinth_projects: Arc<ModrinthProjects>,
    pub modrinth_versions: Arc<ModrinthVersions>,
    pub curseforge_projects: Arc<CurseForgeProjects>,
    pub credentials: Credentials,
    pub api_urls: ApiUrls,
}

impl AppContext {
    pub fn new(store: Arc<Store>) -> Self {
        let limit = RequestLimit::new(REQUESTS_IN_FLIGHT);
        let cached_http = create_cached_http_client(store.http_cache_path(), limit.clone());

        Self {
            store,
            http: create_base_http_client(limit),
            cached_http,
            publishing_http: create_publishing_http_client(),
            modrinth_projects: Arc::default(),
            modrinth_versions: Arc::default(),
            curseforge_projects: Arc::default(),
            credentials: Credentials::default(),
            api_urls: ApiUrls::default(),
        }
    }

    pub fn modrinth(&self) -> ModrinthClient {
        ModrinthClient::with_base_url(self.cached_http.clone(), &self.api_urls.modrinth)
    }

    pub fn curseforge(&self) -> Option<CurseForgeClient> {
        let key = self.credentials.curseforge_api_key.as_ref()?;

        Some(CurseForgeClient::with_base_url(
            self.http.clone(),
            &self.api_urls.curseforge,
            key,
        ))
    }

    pub fn github(&self) -> GitHubClient {
        let token = self.credentials.github_token.clone();
        let http = match token {
            Some(_) => &self.http,
            None => &self.cached_http,
        };

        GitHubClient::with_base_url(http.clone(), &self.api_urls.github, token)
    }

    pub fn hangar(&self) -> HangarClient {
        HangarClient::with_base_url(self.cached_http.clone(), &self.api_urls.hangar)
    }

    pub fn spiget(&self) -> SpigetClient {
        SpigetClient::with_base_url(self.cached_http.clone(), &self.api_urls.spiget)
    }
}
