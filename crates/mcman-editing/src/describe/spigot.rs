use async_trait::async_trait;
use mcman_model::{
    addons::spigot::{resource_id, SpigotAddon},
    satisfies::exact_version,
};
use miette::{IntoDiagnostic, Result};

use crate::{
    describe::{AddonInfo, AddonVersionInfo, DescribeAddon},
    project_page::spigot::date_of,
};
use mcman_resolve::{addon::spigot::find_resource, context::AppContext};

#[async_trait]
impl DescribeAddon for SpigotAddon {
    async fn info(&self, ctx: &AppContext) -> Result<AddonInfo> {
        let client = ctx.spiget();
        let resource = find_resource(&client, &self.resource)
            .await
            .into_diagnostic()?;

        Ok(AddonInfo {
            icon: Some(client.icon_url(resource.id)),
            page: self.page(),
            downloads: Some(resource.downloads),
            title: resource.name,
            summary: Some(resource.tag).filter(|summary| !summary.is_empty()),
            ..AddonInfo::default()
        })
    }

    async fn version_info(&self, ctx: &AppContext) -> Result<Option<AddonVersionInfo>> {
        let pinned =
            exact_version(self.version.as_deref()).and_then(|version| version.parse().ok());
        let (Some(resource), Some(version)) = (resource_id(&self.resource), pinned) else {
            return Ok(None);
        };
        let found = ctx
            .spiget()
            .version(resource, version)
            .await
            .into_diagnostic()?;

        Ok(found.map(|version| AddonVersionInfo {
            published: date_of(version.release_date),
            name: version.name,
            ..AddonVersionInfo::default()
        }))
    }
}
