use async_trait::async_trait;
use mcman_api::github::{GitHubAssetState, GitHubClient, GitHubNewRelease, GitHubRelease};
use miette::{bail, Result};

use crate::release::{PackRelease, ReleaseUpload, UploadChannel};
use mcman_model::addons::github::RepositoryName;
use mcman_resolve::context::AppContext;

// What GitHub leaves in a release when an upload to it fails.

pub(crate) struct GitHubUpload {
    ctx: AppContext,
    repository: RepositoryName,
    found: Option<GitHubRelease>,
}

impl GitHubUpload {
    pub async fn prepare(
        ctx: &AppContext,
        repository: &RepositoryName,
        release: &PackRelease,
    ) -> Result<Self> {
        let (owner, name) = (repository.owner(), repository.name());
        let client = client(ctx, ctx.credentials.github_token.clone());
        let tag = &release.version;
        let found = if let Some(found) = client.release_by_tag(owner, name, tag).await? {
            Some(found)
        } else {
            let Some(releases) = client.releases(owner, name).await? else {
                bail!("GitHub has no repository `{repository}`, or the token cannot see it");
            };
            releases.into_iter().find(|found| found.tag_name == *tag)
        };
        let has_the_file = found.iter().flat_map(|found| &found.assets).any(|asset| {
            asset.name == release.file_name && asset.state != GitHubAssetState::Starter
        });
        if has_the_file {
            bail!(
                "GitHub already has `{}` in release `{tag}` of `{repository}`",
                release.file_name
            );
        }

        Ok(Self {
            ctx: ctx.clone(),
            repository: repository.clone(),
            found,
        })
    }
}

fn client(ctx: &AppContext, token: Option<String>) -> GitHubClient {
    GitHubClient::with_base_url(ctx.publishing_http.clone(), &ctx.api_urls.github, token)
}

#[async_trait]
impl ReleaseUpload for GitHubUpload {
    fn note(&self) -> Option<String> {
        Some(match &self.found {
            None => "A new release, tagged with the version.".to_owned(),
            Some(found) if found.draft => format!(
                "Release `{}` is a draft: the file is added to it, its notes stay, and it is published.",
                found.tag_name
            ),
            Some(found) => format!(
                "Release `{}` exists: the file is added to it and its notes stay.",
                found.tag_name
            ),
        })
    }

    fn writes_changelog(&self) -> bool {
        self.found.is_none()
    }

    async fn send(&self, release: &PackRelease, token: &str) -> Result<String> {
        let client = client(&self.ctx, Some(token.to_owned()));
        let (owner, name) = (self.repository.owner(), self.repository.name());
        let filled = if let Some(found) = &self.found {
            found.clone()
        } else {
            let new = GitHubNewRelease {
                tag_name: release.version.clone(),
                name: format!("{} {}", release.pack_name, release.version),
                body: release.changelog.clone(),
                prerelease: release.channel != UploadChannel::Release,
            };
            client.create_draft_release(owner, name, &new).await?
        };
        for asset in &filled.assets {
            if asset.name == release.file_name && asset.state == GitHubAssetState::Starter {
                client.delete_asset(owner, name, asset.id).await?;
            }
        }
        client
            .upload_asset(
                &filled,
                &release.file_name,
                release.contents().await?,
                release.size,
            )
            .await?;
        let shown = if filled.draft {
            client.publish_release(owner, name, filled.id).await?
        } else {
            filled
        };

        Ok(shown
            .html_url
            .unwrap_or_else(|| format!("https://github.com/{}/releases", self.repository)))
    }
}
