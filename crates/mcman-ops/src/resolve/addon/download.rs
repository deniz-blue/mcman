use mcman_model::{addons::download::DownloadAddon, package::ResolvedPackage};
use mcman_output::TaskHandle;

use crate::{
    context::AppContext,
    resolve::{FetchedThisRun, ProviderError, Resolved},
};

pub async fn resolve(
    ctx: &AppContext,
    addon: &DownloadAddon,
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<Resolved<DownloadAddon>, ProviderError> {
    let download = this_run.pin_download(ctx, addon, parent).await?;

    Ok(Resolved::new(
        addon.clone(),
        ResolvedPackage::from(download),
    ))
}
