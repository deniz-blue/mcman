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
        addon::{exact, select::select_build},
        FetchedThisRun, ProviderError, Resolved,
    },
};

pub async fn resolve(
    ctx: &AppContext,
    addon: &GitHubAddon,
    folder: &RelativePath,
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<Resolved<GitHubAddon>, ProviderError> {
    let release = find_release(ctx, addon).await?;
    let asset = select_build(
        &release.assets,
        |asset| &asset.name,
        addon.asset.as_deref(),
        "asset",
        folder,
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
