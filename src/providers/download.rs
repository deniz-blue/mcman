use crate::{
    addons::{download::DownloadAddon, Platform},
    output::Task,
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
        _task: &Task,
    ) -> Result<Resolved<DownloadAddon>, ProviderError> {
        Ok(Resolved::new(
            addon.clone(),
            Package::from_downloads(vec![addon.0.clone()]),
        ))
    }
}
