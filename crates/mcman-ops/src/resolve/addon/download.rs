use async_trait::async_trait;
use mcman_model::{
    addons::{download::DownloadAddon, AddonSource},
    package::ResolvedPackage,
};

use crate::resolve::{
    addon::{ResolveAddon, ResolveContext, ResolvedAddon},
    error::ProviderError,
    Resolved,
};

#[async_trait]
impl ResolveAddon for DownloadAddon {
    async fn resolve(&self, context: &ResolveContext<'_>) -> Result<ResolvedAddon, ProviderError> {
        let download = context.pin_download(self).await?;
        let resolved = AddonSource::Download(self.clone());

        Ok(Resolved::new(resolved, ResolvedPackage::from(download)))
    }
}
