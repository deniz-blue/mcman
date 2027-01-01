use async_trait::async_trait;
use mcman_api::github::GitHubRelease;
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{download::DownloadAddon, github::GitHubAddon, AddonSource},
    package::ResolvedPackage,
    platform::Platform,
    version::LATEST,
};

use crate::{
    addon::{exact, loader_names, ResolveAddon, ResolveContext, ResolvedAddon},
    context::AppContext,
    error::ProviderError,
    Resolved,
};

#[async_trait]
impl ResolveAddon for GitHubAddon {
    async fn resolve(&self, context: &ResolveContext<'_>) -> Result<ResolvedAddon, ProviderError> {
        let release = find_release(context.app, self).await?;
        let asset = context.select_build(
            &release.assets,
            |asset| &asset.name,
            self.asset.as_deref(),
            "asset",
        )?;
        let checksums = asset
            .sha256()
            .map(|digest| Checksums::new(ChecksumAlgorithm::Sha256, digest.to_owned()))
            .transpose()?;

        let request = DownloadAddon {
            url: asset.browser_download_url.clone(),
            path: RelativePath::parse(&asset.name)?,
            checksums,
            size: Some(asset.size),
        };
        let download = context.pin_download(&request).await?;
        let resolved = AddonSource::GitHub(Self {
            repository: self.repository.clone(),
            tag: Some(release.tag_name.clone()),
            asset: Some(asset.name.clone()),
        });

        Ok(Resolved::new(resolved, ResolvedPackage::from(download)))
    }

    fn platforms_asked_about(&self, platforms: &[Platform]) -> Vec<Platform> {
        loader_names(platforms).collect()
    }
}

async fn find_release(
    ctx: &AppContext,
    addon: &GitHubAddon,
) -> Result<GitHubRelease, ProviderError> {
    let (owner, repository) = (addon.repository.owner(), addon.repository.name());
    let client = ctx.github();
    let tag = exact(&addon.tag);
    let release = match tag {
        Some(tag) => client.release_by_tag(owner, repository, tag).await?,
        None => client.latest_release(owner, repository).await?,
    };

    release.ok_or_else(|| ProviderError::NotFound {
        kind: "GitHub release",
        name: format!("{} {}", addon.repository, tag.unwrap_or(LATEST)),
    })
}
