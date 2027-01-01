use async_trait::async_trait;
use mcman_model::addons::{download::DownloadAddon, AddonSource};

use crate::{
    addon::{ResolveAddon, ResolveContext, ResolvedAddon},
    error::ProviderError,
};

#[async_trait]
impl ResolveAddon for DownloadAddon {
    async fn resolve(&self, context: &ResolveContext<'_>) -> Result<ResolvedAddon, ProviderError> {
        let download = context.pin_download(self).await?;
        let resolved = AddonSource::Download(self.clone());

        Ok(ResolvedAddon::downloading(resolved, &download))
    }
}
