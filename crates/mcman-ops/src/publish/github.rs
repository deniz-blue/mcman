use async_trait::async_trait;
use mcman_api::github::{GitHubClient, GitHubNewRelease, GitHubRelease};
use miette::{bail, Result};

use crate::{
    context::AppContext,
    publish::release::{Channel, Release, ReleaseUpload},
};

// What GitHub leaves in a release when an upload to it fails.
const UNFINISHED_ASSET: &str = "starter";

pub(crate) struct GitHubUpload {
    ctx: AppContext,
    owner: String,
    repository: String,
    found: Option<GitHubRelease>,
}

impl GitHubUpload {
    pub async fn prepare(
        ctx: &AppContext,
        owner: &str,
        repository: &str,
        release: &Release,
    ) -> Result<Self> {
        let client = client(ctx, ctx.credentials.github_token.clone());
        let tag = &release.version;
        let found = match client.release_by_tag(owner, repository, tag).await? {
            Some(found) => Some(found),
            None => {
                let Some(releases) = client.releases(owner, repository).await? else {
                    bail!("GitHub has no repository `{owner}/{repository}`, or the token cannot see it");
                };
                releases.into_iter().find(|found| found.tag_name == *tag)
            }
        };
        let has_the_file = found
            .iter()
            .flat_map(|found| &found.assets)
            .any(|asset| asset.name == release.file_name && asset.state != UNFINISHED_ASSET);
        if has_the_file {
            bail!(
                "GitHub already has `{}` in release `{tag}` of `{owner}/{repository}`",
                release.file_name
            );
        }

        Ok(Self {
            ctx: ctx.clone(),
            owner: owner.to_owned(),
            repository: repository.to_owned(),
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

    async fn send(&self, release: &Release, token: &str) -> Result<String> {
        let client = client(&self.ctx, Some(token.to_owned()));
        let (owner, repository) = (&self.owner, &self.repository);
        let filled = match &self.found {
            Some(found) => found.clone(),
            None => {
                let new = GitHubNewRelease {
                    tag_name: release.version.clone(),
                    name: format!("{} {}", release.pack_name, release.version),
                    body: release.changelog.clone(),
                    prerelease: release.channel != Channel::Release,
                };
                client.create_draft_release(owner, repository, &new).await?
            }
        };
        for asset in &filled.assets {
            if asset.name == release.file_name && asset.state == UNFINISHED_ASSET {
                client.delete_asset(owner, repository, asset.id).await?;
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
        let shown = match filled.draft {
            true => client.publish_release(owner, repository, filled.id).await?,
            false => filled,
        };

        Ok(shown
            .html_url
            .unwrap_or_else(|| format!("https://github.com/{owner}/{repository}/releases")))
    }
}
