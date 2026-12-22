use mcman_api::github::{GitHubClient, GitHubRelease};
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{download::DownloadAddon, github::GitHubAddon},
    package::ResolvedPackage,
    satisfies::LATEST,
};
use mcman_output::TaskHandle;

use crate::{
    context::AppContext,
    resolve::{
        addon::{exact, select::select_by_name},
        FetchedThisRun, ProviderError, Resolved,
    },
};

pub async fn resolve(
    ctx: &AppContext,
    addon: &GitHubAddon,
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<Resolved<GitHubAddon>, ProviderError> {
    let release = find_release(ctx, addon).await?;
    let asset = select_by_name(
        &release.assets,
        |asset| &asset.name,
        addon.asset.as_deref(),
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
    let download = this_run.pin_download(ctx, &request, parent).await?;
    let resolved = GitHubAddon {
        repository: addon.repository.clone(),
        tag: Some(release.tag_name.clone()),
        asset: Some(asset.name.clone()),
    };

    Ok(Resolved::new(resolved, ResolvedPackage::from(download)))
}

async fn find_release(
    ctx: &AppContext,
    addon: &GitHubAddon,
) -> Result<GitHubRelease, ProviderError> {
    let (owner, repository) = addon
        .repository
        .split_once('/')
        .filter(|(owner, repository)| {
            !owner.is_empty() && !repository.is_empty() && !repository.contains('/')
        })
        .ok_or_else(|| ProviderError::NotARepository {
            text: addon.repository.clone(),
        })?;
    let token = ctx.credentials.github_token.clone();
    let http = match token {
        Some(_) => &ctx.http,
        None => &ctx.cached_http,
    };
    let client = GitHubClient::with_base_url(http.clone(), &ctx.api_urls.github, token);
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
