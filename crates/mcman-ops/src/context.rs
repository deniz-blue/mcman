use std::sync::Arc;

use mcman_api::curseforge::CURSEFORGE_API;
use mcman_io::{
    http::{create_base_http_client, create_cached_http_client},
    request_limit::RequestLimit,
};
use mcman_store::Store;
use reqwest_middleware::ClientWithMiddleware;

use crate::resolve::ModrinthProjects;

pub const CONCURRENCY: usize = 8;
pub const REQUESTS_IN_FLIGHT: usize = 8;

#[derive(Clone, Default)]
pub struct Credentials {
    pub curseforge_api_key: Option<String>,
}

#[derive(Clone)]
pub struct AppContext {
    pub store: Arc<Store>,
    pub http: ClientWithMiddleware,
    pub cached_http: ClientWithMiddleware,
    pub modrinth_projects: Arc<ModrinthProjects>,
    pub credentials: Credentials,
    pub curseforge_api_url: String,
}

impl AppContext {
    pub fn new(store: Arc<Store>) -> Self {
        let limit = RequestLimit::new(REQUESTS_IN_FLIGHT);
        let cached_http = create_cached_http_client(store.http_cache_path(), limit.clone());

        Self {
            store,
            http: create_base_http_client(limit),
            cached_http,
            modrinth_projects: Arc::default(),
            credentials: Credentials::default(),
            curseforge_api_url: CURSEFORGE_API.to_owned(),
        }
    }
}
