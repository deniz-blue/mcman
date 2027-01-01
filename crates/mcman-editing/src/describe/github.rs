use async_trait::async_trait;
use mcman_api::github::GitHubRelease;
use mcman_edit::ReleaseFile;
use mcman_model::{addons::github::GitHubAddon, version::exact_version};
use miette::{IntoDiagnostic, Result};
use url::Url;

use crate::{
    describe::DescribeAddon,
    project_page::github::repository,
    providers::{ListedChannel, PublishedProject, PublishedRelease},
};
use mcman_resolve::context::AppContext;

impl From<GitHubRelease> for PublishedRelease {
    fn from(release: GitHubRelease) -> Self {
        let channel = if release.prerelease {
            ListedChannel::PreRelease
        } else {
            ListedChannel::Release
        };

        Self {
            file: ReleaseFile {
                version_id: release.tag_name.clone(),
                version_number: release.tag_name,
                ..ReleaseFile::default()
            },
            channel,
            date: release
                .published_at
                .iter()
                .flat_map(|at| at.chars().take(10))
                .collect(),
            changelog: release.body.unwrap_or_default(),
            page: release.html_url.and_then(|url| Url::parse(&url).ok()),
            ..Self::default()
        }
    }
}

#[async_trait]
impl DescribeAddon for GitHubAddon {
    async fn info(&self, ctx: &AppContext) -> Result<PublishedProject> {
        let project = PublishedProject::from(repository(ctx, &self.repository).await?);

        Ok(PublishedProject {
            title: project.slug.clone(),
            ..project
        })
    }

    async fn version_info(&self, ctx: &AppContext) -> Result<Option<PublishedRelease>> {
        let Some(tag) = exact_version(self.tag.as_deref()) else {
            return Ok(None);
        };
        let found = ctx
            .github()
            .release_by_tag(self.repository.owner(), self.repository.name(), tag)
            .await
            .into_diagnostic()?;

        Ok(found.map(PublishedRelease::from))
    }
}
