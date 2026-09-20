use crate::{
    addons::{download::DownloadAddon, Platform},
    output::TaskHandle,
    package::Package,
    providers::{AddonResolver, ProviderError, Resolved},
};

pub struct Downloads;

impl AddonResolver for Downloads {
    type Addon = DownloadAddon;

    async fn resolve(
        &self,
        addon: &DownloadAddon,
        _platforms: &[Platform],
        _task: &TaskHandle,
    ) -> Result<Resolved<DownloadAddon>, ProviderError> {
        Ok(Resolved::new(
            addon.clone(),
            Package::from_downloads(vec![addon.0.clone()]),
        ))
    }
}
