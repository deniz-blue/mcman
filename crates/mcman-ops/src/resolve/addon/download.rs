use mcman_model::{addons::download::DownloadAddon, package::ResolvedPackage};
use mcman_output::TaskHandle;

use crate::{
    context::AppContext,
    resolve::{pin::pin_download, ProviderError, Resolved},
};

pub async fn resolve(
    ctx: &AppContext,
    addon: &DownloadAddon,
    parent: &TaskHandle,
) -> Result<Resolved<DownloadAddon>, ProviderError> {
    let download = pin_download(&ctx.http, &ctx.store, addon, parent).await?;

    Ok(Resolved::new(
        addon.clone(),
        ResolvedPackage::from(download),
    ))
}
