use async_trait::async_trait;
use mcman_api::github::GitHubRelease;
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{download::DownloadAddon, github::GitHubAddon, AddonSource},
    package::ResolvedPackage,
    satisfies::LATEST,
};

use crate::{
    context::AppContext,
    resolve::{
        addon::{exact, ResolveAddon, ResolveContext, ResolvedAddon},
        error::ProviderError,
        Resolved,
    },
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
}

pub fn owner_and_name(repository: &str) -> Result<(&str, &str), ProviderError> {
    repository
        .split_once('/')
        .filter(|(owner, name)| !owner.is_empty() && !name.is_empty() && !name.contains('/'))
        .ok_or_else(|| ProviderError::NotARepository {
            text: repository.to_owned(),
        })
}

async fn find_release(
    ctx: &AppContext,
    addon: &GitHubAddon,
) -> Result<GitHubRelease, ProviderError> {
    let (owner, repository) = owner_and_name(&addon.repository)?;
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
