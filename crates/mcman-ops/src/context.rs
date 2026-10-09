use std::sync::Arc;

use mcman_io::http::{create_base_http_client, create_cached_http_client};
use mcman_store::Store;
use reqwest_middleware::ClientWithMiddleware;

pub const CONCURRENCY: usize = 8;

#[derive(Clone)]
pub struct AppContext {
    pub store: Arc<Store>,
    pub http: ClientWithMiddleware,
    pub cached_http: ClientWithMiddleware,
}

impl AppContext {
    pub fn new(store: Arc<Store>) -> Self {
        let cached_http = create_cached_http_client(store.http_cache_path());

        Self {
            store,
            http: create_base_http_client(),
            cached_http,
        }
    }
}
