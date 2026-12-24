use async_trait::async_trait;
use mcman_api::hangar::{HangarProject, HangarVersion};
use mcman_model::addons::{hangar::HangarAddon, version_request::VersionRequest};
use miette::{IntoDiagnostic, Result};
use url::Url;

use crate::{
    context::AppContext,
    editing::{
        describe::{AddonInfo, AddonVersionInfo, DescribeAddon},
        project_page::hangar::{client, named, page_url},
    },
};

impl AddonInfo for HangarProject {
    fn title(&self) -> String {
        self.name.clone()
    }

    fn summary(&self) -> Option<&str> {
        Some(self.description.as_str()).filter(|summary| !summary.is_empty())
    }

    fn icon(&self) -> Option<&str> {
        self.avatar_url.as_deref()
    }

    fn downloads(&self) -> Option<u64> {
        Some(self.stats.downloads)
    }

    fn page(&self) -> Option<Url> {
        Url::parse(&page_url(self)).ok()
    }
}

impl AddonVersionInfo for HangarVersion {
    fn name(&self) -> String {
        self.name.clone()
    }

    fn channel(&self) -> Option<&str> {
        let name = self.channel.as_ref()?.name.as_str();

        Some(match name {
            "Release" => "release",
            "Beta" => "beta",
            "Alpha" => "alpha",
            "Snapshot" => "snapshot",
            own => own,
        })
    }

    fn published(&self) -> Option<&str> {
        Some(self.created_at.as_str()).filter(|date| !date.is_empty())
    }

    fn changelog(&self) -> Option<&str> {
        self.description.as_deref().filter(|text| !text.is_empty())
    }
}

#[async_trait]
impl DescribeAddon for HangarAddon {
    async fn info(&self, ctx: &AppContext) -> Result<Box<dyn AddonInfo>> {
        let project = named(&client(ctx), &self.project).await?;

        Ok(Box::new(project))
    }

    async fn version_info(&self, ctx: &AppContext) -> Result<Option<Box<dyn AddonVersionInfo>>> {
        let Some(version) = VersionRequest::of(self.version.as_deref()).exact() else {
            return Ok(None);
        };
        let found = client(ctx)
            .version(&self.project, version)
            .await
            .into_diagnostic()?;

        Ok(found.map(|version| Box::new(version) as Box<dyn AddonVersionInfo>))
    }
}
