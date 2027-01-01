use async_trait::async_trait;
use mcman_edit::ReleaseFile;
use mcman_model::{
    addons::spigot::{resource_id, SpigotAddon},
    version::exact_version,
};
use miette::{IntoDiagnostic, Result};

use crate::{
    describe::DescribeAddon,
    project_page::spigot::date_of,
    providers::{PublishedProject, PublishedRelease},
};
use mcman_resolve::{addon::spigot::find_resource, context::AppContext};

#[async_trait]
impl DescribeAddon for SpigotAddon {
    async fn info(&self, ctx: &AppContext) -> Result<PublishedProject> {
        let client = ctx.spiget();
        let resource = find_resource(&client, &self.resource)
            .await
            .into_diagnostic()?;

        Ok(PublishedProject {
            icon: Some(client.icon_url(resource.id)),
            page: self.page(),
            downloads: Some(resource.downloads),
            title: resource.name,
            summary: resource.tag,
            ..PublishedProject::default()
        })
    }

    async fn version_info(&self, ctx: &AppContext) -> Result<Option<PublishedRelease>> {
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

        Ok(found.map(|version| PublishedRelease {
            date: date_of(version.release_date).unwrap_or_default(),
            file: ReleaseFile {
                version_id: version.id.to_string(),
                version_number: version.name,
                ..ReleaseFile::default()
            },
            ..PublishedRelease::default()
        }))
    }
}
