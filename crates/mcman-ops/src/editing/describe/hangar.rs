use async_trait::async_trait;
use mcman_api::hangar::{HangarProject, HangarVersion};
use mcman_model::addons::{hangar::HangarAddon, version_request::VersionRequest};
use miette::{IntoDiagnostic, Result};
use url::Url;

use crate::{
    context::AppContext,
    editing::{
        describe::{AddonInfo, AddonVersionInfo, DescribeAddon},
        project_page::hangar::{named, page_url},
    },
};

impl From<HangarProject> for AddonInfo {
    fn from(project: HangarProject) -> Self {
        Self {
            page: Url::parse(&page_url(&project)).ok(),
            title: project.name,
            summary: Some(project.description).filter(|summary| !summary.is_empty()),
            icon: project.avatar_url,
            downloads: Some(project.stats.downloads),
            ..Self::default()
        }
    }
}

impl From<HangarVersion> for AddonVersionInfo {
    fn from(version: HangarVersion) -> Self {
        let channel = version.channel.map(|channel| match channel.name.as_str() {
            "Release" => "release".to_owned(),
            "Beta" => "beta".to_owned(),
            "Alpha" => "alpha".to_owned(),
            "Snapshot" => "snapshot".to_owned(),
            _ => channel.name,
        });

        Self {
            name: version.name,
            channel,
            published: Some(version.created_at).filter(|date| !date.is_empty()),
            changelog: version.description.filter(|text| !text.is_empty()),
            ..Self::default()
        }
    }
}

#[async_trait]
impl DescribeAddon for HangarAddon {
    async fn info(&self, ctx: &AppContext) -> Result<AddonInfo> {
        let project = named(&ctx.hangar(), &self.project).await?;

        Ok(project.into())
    }

    async fn version_info(&self, ctx: &AppContext) -> Result<Option<AddonVersionInfo>> {
        let Some(version) = VersionRequest::of(self.version.as_deref()).exact() else {
            return Ok(None);
        };
        let found = ctx
            .hangar()
            .version(&self.project, version)
            .await
            .into_diagnostic()?;

        Ok(found.map(AddonVersionInfo::from))
    }
}
