use async_trait::async_trait;
use mcman_api::github::{GitHubRelease, GitHubRepository};
use mcman_model::{addons::github::GitHubAddon, satisfies::exact_version};
use miette::{IntoDiagnostic, Result};
use url::Url;

use crate::{
    describe::{AddonInfo, AddonVersionInfo, DescribeAddon},
    project_page::github::repository,
    releases::ListedChannel,
};
use mcman_resolve::context::AppContext;

impl From<GitHubRepository> for AddonInfo {
    fn from(repository: GitHubRepository) -> Self {
        Self {
            page: Url::parse(&repository.page_url()).ok(),
            title: repository.full_name,
            summary: repository.description.filter(|text| !text.is_empty()),
            icon: repository.owner.and_then(|owner| owner.avatar_url),
            ..Self::default()
        }
    }
}

impl From<GitHubRelease> for AddonVersionInfo {
    fn from(release: GitHubRelease) -> Self {
        let channel = if release.prerelease {
            ListedChannel::PreRelease
        } else {
            ListedChannel::Release
        };

        Self {
            name: release.tag_name,
            channel: Some(channel),
            published: release.published_at,
            changelog: release.body.filter(|text| !text.is_empty()),
            page: release.html_url.and_then(|url| Url::parse(&url).ok()),
        }
    }
}

#[async_trait]
impl DescribeAddon for GitHubAddon {
    async fn info(&self, ctx: &AppContext) -> Result<AddonInfo> {
        Ok(repository(ctx, &self.repository).await?.into())
    }

    async fn version_info(&self, ctx: &AppContext) -> Result<Option<AddonVersionInfo>> {
        let Some(tag) = exact_version(self.tag.as_deref()) else {
            return Ok(None);
        };
        let found = ctx
            .github()
            .release_by_tag(self.repository.owner(), self.repository.name(), tag)
            .await
            .into_diagnostic()?;

        Ok(found.map(AddonVersionInfo::from))
    }
}
