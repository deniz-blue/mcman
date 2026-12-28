use async_trait::async_trait;
use mcman_api::github::{GitHubRelease, GitHubRepository};
use mcman_model::addons::{github::GitHubAddon, version_request::VersionRequest};
use miette::{IntoDiagnostic, Result};
use url::Url;

use crate::{
    context::AppContext,
    editing::{
        describe::{AddonInfo, AddonVersionInfo, DescribeAddon},
        project_page::github::repository,
        Link, ListedChannel,
    },
    resolve::addon::github::owner_and_name,
};

fn page_of(repository: &str, tag: Option<&str>) -> Option<Url> {
    Link::GitHub {
        repository: repository.to_owned(),
        tag: tag.map(str::to_owned),
        asset: None,
    }
    .page()
}

impl From<GitHubRepository> for AddonInfo {
    fn from(repository: GitHubRepository) -> Self {
        Self {
            page: page_of(&repository.full_name, None),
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
        let Some(tag) = VersionRequest::of(self.tag.as_deref()).exact() else {
            return Ok(None);
        };
        let (owner, name) = owner_and_name(&self.repository)?;
        let found = ctx
            .github()
            .release_by_tag(owner, name, tag)
            .await
            .into_diagnostic()?;

        Ok(found.map(AddonVersionInfo::from))
    }

    fn offline_page(&self) -> Option<Url> {
        owner_and_name(&self.repository).ok()?;

        page_of(&self.repository, None)
    }

    fn offline_version_page(&self) -> Option<Url> {
        owner_and_name(&self.repository).ok()?;
        let tag = VersionRequest::of(self.tag.as_deref()).exact()?;

        page_of(&self.repository, Some(tag))
    }
}
