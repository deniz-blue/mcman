use async_trait::async_trait;
use mcman_api::github::{GitHubRelease, GitHubRepository};
use mcman_model::addons::{github::GitHubAddon, version_request::VersionRequest};
use miette::{IntoDiagnostic, Result};
use url::Url;

use crate::{
    context::AppContext,
    editing::{
        describe::{AddonInfo, AddonVersionInfo, DescribeAddon},
        find::github::{client, split},
        project_page::github::repository,
        Link,
    },
};

fn page_of(repository: &str, tag: Option<&str>) -> Option<Url> {
    Link::GitHub {
        repository: repository.to_owned(),
        tag: tag.map(str::to_owned),
        asset: None,
    }
    .page()
}

impl AddonInfo for GitHubRepository {
    fn title(&self) -> String {
        self.full_name.clone()
    }

    fn summary(&self) -> Option<&str> {
        self.description.as_deref().filter(|text| !text.is_empty())
    }

    fn icon(&self) -> Option<&str> {
        self.owner.as_ref()?.avatar_url.as_deref()
    }

    fn page(&self) -> Option<Url> {
        page_of(&self.full_name, None)
    }
}

impl AddonVersionInfo for GitHubRelease {
    fn name(&self) -> String {
        self.tag_name.clone()
    }

    fn channel(&self) -> Option<&str> {
        Some(match self.prerelease {
            true => "pre-release",
            false => "release",
        })
    }

    fn published(&self) -> Option<&str> {
        self.published_at.as_deref()
    }

    fn changelog(&self) -> Option<&str> {
        self.body.as_deref().filter(|text| !text.is_empty())
    }

    fn page(&self) -> Option<Url> {
        Url::parse(self.html_url.as_deref()?).ok()
    }
}

#[async_trait]
impl DescribeAddon for GitHubAddon {
    async fn info(&self, ctx: &AppContext) -> Result<Box<dyn AddonInfo>> {
        Ok(Box::new(repository(ctx, &self.repository).await?))
    }

    async fn version_info(&self, ctx: &AppContext) -> Result<Option<Box<dyn AddonVersionInfo>>> {
        let Some(tag) = VersionRequest::of(self.tag.as_deref()).exact() else {
            return Ok(None);
        };
        let (owner, name) = split(&self.repository)?;
        let found = client(ctx)
            .release_by_tag(owner, name, tag)
            .await
            .into_diagnostic()?;

        Ok(found.map(|release| Box::new(release) as Box<dyn AddonVersionInfo>))
    }

    fn offline_page(&self) -> Option<Url> {
        split(&self.repository).ok()?;

        page_of(&self.repository, None)
    }

    fn offline_version_page(&self) -> Option<Url> {
        split(&self.repository).ok()?;
        let tag = VersionRequest::of(self.tag.as_deref()).exact()?;

        page_of(&self.repository, Some(tag))
    }

    fn allows_a_lookup_per_row(&self, ctx: &AppContext) -> bool {
        ctx.credentials.github_token.is_some()
    }
}
