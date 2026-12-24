use async_trait::async_trait;
use mcman_api::spiget::SpigetResource;
use mcman_model::addons::{spigot::SpigotAddon, version_request::VersionRequest};
use miette::{IntoDiagnostic, Result};
use url::Url;

use crate::{
    context::AppContext,
    editing::{
        describe::{AddonInfo, AddonVersionInfo, DescribeAddon},
        project_page::spigot::{date_of, page_url},
    },
    resolve::addon::spigot::{client, find_resource, resource_id},
};

struct SpigotResourceInfo {
    resource: SpigetResource,
    icon: String,
}

impl AddonInfo for SpigotResourceInfo {
    fn title(&self) -> String {
        self.resource.name.clone()
    }

    fn summary(&self) -> Option<&str> {
        Some(self.resource.tag.as_str()).filter(|summary| !summary.is_empty())
    }

    fn icon(&self) -> Option<&str> {
        Some(&self.icon)
    }

    fn downloads(&self) -> Option<u64> {
        Some(self.resource.downloads)
    }

    fn page(&self) -> Option<Url> {
        page_url(self.resource.id)
    }
}

struct SpigotVersionInfo {
    name: String,
    published: Option<String>,
}

impl AddonVersionInfo for SpigotVersionInfo {
    fn name(&self) -> String {
        self.name.clone()
    }

    fn published(&self) -> Option<&str> {
        self.published.as_deref()
    }
}

#[async_trait]
impl DescribeAddon for SpigotAddon {
    async fn info(&self, ctx: &AppContext) -> Result<Box<dyn AddonInfo>> {
        let client = client(ctx);
        let resource = find_resource(&client, &self.resource)
            .await
            .into_diagnostic()?;
        let icon = client.icon_url(resource.id);

        Ok(Box::new(SpigotResourceInfo { resource, icon }))
    }

    async fn version_info(&self, ctx: &AppContext) -> Result<Option<Box<dyn AddonVersionInfo>>> {
        let pinned = VersionRequest::of(self.version.as_deref())
            .exact()
            .and_then(|version| version.parse().ok());
        let (Some(resource), Some(version)) = (resource_id(&self.resource), pinned) else {
            return Ok(None);
        };
        let found = client(ctx)
            .version(resource, version)
            .await
            .into_diagnostic()?;

        Ok(found.map(|version| {
            let info = SpigotVersionInfo {
                published: date_of(version.release_date),
                name: version.name,
            };

            Box::new(info) as Box<dyn AddonVersionInfo>
        }))
    }

    fn offline_page(&self) -> Option<Url> {
        page_url(resource_id(&self.resource)?)
    }
}
