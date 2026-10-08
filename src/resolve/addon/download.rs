use std::sync::Arc;

use reqwest_middleware::ClientWithMiddleware;

use crate::{
    addons::download::DownloadAddon,
    context::AppContext,
    output::TaskHandle,
    package::Package,
    platform::Platform,
    resolve::{
        addon::AddonResolver, pin::pin_download, satisfies::is_none_or_eq, ProviderError, Resolved,
        Satisfies,
    },
    store::Store,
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

        Ok(Resolved::new(addon.clone(), Package::from(download)))
    }
}

impl Satisfies for DownloadAddon {
    fn satisfies(&self, request: &Self) -> bool {
        self.url == request.url
            && self.path == request.path
            && is_none_or_eq(request.checksums.as_ref(), self.checksums.as_ref())
            && is_none_or_eq(request.size.as_ref(), self.size.as_ref())
    }
}
