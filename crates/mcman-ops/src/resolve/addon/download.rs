use std::sync::Arc;

use mcman_model::{addons::download::DownloadAddon, package::ResolvedPackage, platform::Platform};
use mcman_output::TaskHandle;
use mcman_store::Store;
use reqwest_middleware::ClientWithMiddleware;

use crate::{
    context::AppContext,
    resolve::{addon::AddonResolver, pin::pin_download, ProviderError, Resolved},
};

pub struct Downloads {
    http: ClientWithMiddleware,
    store: Arc<Store>,
}

impl Downloads {
    pub fn new(ctx: &AppContext) -> Self {
        Self {
            http: ctx.http.clone(),
            store: ctx.store.clone(),
        }
    }
}

impl AddonResolver for Downloads {
    type Addon = DownloadAddon;

    async fn resolve(
        &self,
        addon: &DownloadAddon,
        _platforms: &[Platform],
        parent: &TaskHandle,
    ) -> Result<Resolved<DownloadAddon>, ProviderError> {
        let download = pin_download(&self.http, &self.store, addon, parent).await?;

        Ok(Resolved::new(
            addon.clone(),
            ResolvedPackage::from(download),
        ))
    }
}
