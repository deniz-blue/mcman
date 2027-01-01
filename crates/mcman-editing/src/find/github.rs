use glob::Pattern;
use mcman_api::github::GitHubRelease;
use mcman_model::addons::{
    github::{GitHubAddon, RepositoryName},
    AddonSource,
};
use miette::{miette, IntoDiagnostic, Result};

use crate::find::{FindRequest, GitHubListing, NextStep, SearchResult, RESULTS};
use crate::providers::day_of;
use mcman_resolve::context::AppContext;

const CHECKSUM_FILES: [&str; 5] = [".asc", ".md5", ".sha1", ".sha256", ".sha512"];

fn releases_of_repository(repository: RepositoryName) -> SearchResult {
    SearchResult::new(
        repository.to_string(),
        NextStep::Open(GitHubListing::Releases(GitHubAddon::latest_of(repository))),
    )
}

pub async fn find(
    ctx: &AppContext,
    request: &FindRequest,
    written: Option<AddonSource>,
) -> Result<Vec<SearchResult>> {
    let text = request.text.trim();

    if let Some(AddonSource::GitHub(addon)) = written {
        return match &addon.tag {
            Some(tag) => tagged(ctx, &addon, tag).await,
            None => Ok(vec![releases_of_repository(addon.repository)]),
        };
    }
    if let Ok(repository) = text.parse() {
        return Ok(vec![releases_of_repository(repository)]);
    }
    if text.is_empty() {
        return Ok(Vec::new());
    }

    let found = ctx
        .github()
        .search_repositories(text, RESULTS)
        .await
        .into_diagnostic()?;

    Ok(found
        .into_iter()
        .filter_map(|found| {
            let repository = found.full_name.parse().ok()?;

            Some(
                releases_of_repository(repository)
                    .with_icon(found.owner.and_then(|owner| owner.avatar_url))
                    .with_description(found.description.unwrap_or_default())
                    .with_note(format!("★ {}", found.stargazers_count)),
            )
        })
        .collect())
}

async fn tagged(ctx: &AppContext, written: &GitHubAddon, tag: &str) -> Result<Vec<SearchResult>> {
    let repository = &written.repository;
    let release = ctx
        .github()
        .release_by_tag(repository.owner(), repository.name(), tag)
        .await
        .into_diagnostic()?
        .ok_or_else(|| miette!("{repository} has no release `{tag}`"))?;
    let names = asset_names(&release);

    let of_the_tag = GitHubAddon {
        asset: None,
        ..written.clone()
    };

    Ok(match &written.asset {
        Some(asset) if installable(&release).contains(asset) => {
            vec![picked(&of_the_tag, false, &names, asset)]
        }
        _ => assets(&of_the_tag, false, &names),
    })
}

fn asset_names(release: &GitHubRelease) -> Vec<String> {
    release
        .assets
        .iter()
        .map(|asset| asset.name.clone())
        .collect()
}

fn is_installable(asset_name: &str) -> bool {
    !CHECKSUM_FILES.iter().any(|end| asset_name.ends_with(end))
}

pub(crate) fn installable(release: &GitHubRelease) -> Vec<String> {
    let mut names = asset_names(release);
    names.retain(|name| is_installable(name));

    names
}

pub async fn releases(ctx: &AppContext, repository: &RepositoryName) -> Result<Vec<SearchResult>> {
    let releases = ctx
        .github()
        .releases(repository.owner(), repository.name())
        .await
        .into_diagnostic()?
        .ok_or_else(|| miette!("GitHub has no repository `{repository}`"))?;

    let listed = listed(repository, &releases);
    if listed.is_empty() {
        return Err(miette!("no release of {repository} has files to download"));
    }

    Ok(listed)
}

fn listed(repository: &RepositoryName, releases: &[GitHubRelease]) -> Vec<SearchResult> {
    let latest = releases
        .iter()
        .find(|release| !release.draft && !release.prerelease)
        .map(|release| release.tag_name.as_str());

    releases
        .iter()
        .filter(|release| !release.draft && !installable(release).is_empty())
        .map(|release| {
            let tag = release.tag_name.clone();
            let is_latest = latest == Some(tag.as_str());
            let names = installable(release);
            let then = match (release.assets.len(), names.as_slice()) {
                (1, [_]) => NextStep::Add(AddonSource::GitHub(GitHubAddon {
                    repository: repository.clone(),
                    tag: (!is_latest).then(|| tag.clone()),
                    asset: None,
                })),
                _ => NextStep::Open(GitHubListing::Assets {
                    release: GitHubAddon {
                        repository: repository.clone(),
                        tag: Some(tag.clone()),
                        asset: None,
                    },
                    is_latest,
                    assets: asset_names(release),
                }),
            };
            let date = release
                .published_at
                .as_deref()
                .and_then(day_of)
                .unwrap_or_default();
            let channel = match (is_latest, release.prerelease) {
                (true, _) => "  latest",
                (_, true) => "  pre-release",
                _ => "",
            };

            SearchResult::new(tag, then).with_note(format!("{date}{channel}"))
        })
        .collect()
}

pub fn assets(release: &GitHubAddon, is_latest: bool, all: &[String]) -> Vec<SearchResult> {
    all.iter()
        .filter(|name| is_installable(name))
        .map(|name| picked(release, is_latest, all, name))
        .collect()
}

fn picked(release: &GitHubAddon, is_latest: bool, all: &[String], name: &str) -> SearchResult {
    let floating = is_latest
        .then(|| pattern_across_releases(release.tag.as_deref()?, name, all))
        .flatten();
    let tag = release.tag.clone().filter(|_| floating.is_none());
    let asset = match (all.len(), floating) {
        (1, _) => None,
        (_, Some(pattern)) => Some(pattern),
        (_, None) => Some(Pattern::escape(name)),
    };

    SearchResult::new(
        name,
        NextStep::Add(AddonSource::GitHub(GitHubAddon {
            repository: release.repository.clone(),
            tag,
            asset,
        })),
    )
}

fn pattern_across_releases(tag: &str, name: &str, all: &[String]) -> Option<String> {
    if all.len() == 1 {
        return Some(name.to_owned());
    }
    let version = tag.trim_start_matches('v');
    let (before, after) = name.rsplit_once(version).filter(|_| !version.is_empty())?;
    let pattern = format!("{}*{}", Pattern::escape(before), Pattern::escape(after));
    let glob = Pattern::new(&pattern).ok()?;
    let matching = all.iter().filter(|other| glob.matches(other)).count();

    (matching == 1).then_some(pattern)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn a_path_typed_into_the_search_is_not_a_repository() {
        for text in ["./x", "../x", "x/.."] {
            assert!(text.parse::<RepositoryName>().is_err(), "{text}");
        }
    }

    #[test]
    fn the_version_in_an_asset_name_becomes_a_wildcard() {
        let all = names(&["EssentialsX-2.22.1.jar", "EssentialsXChat-2.22.1.jar"]);

        assert_eq!(
            pattern_across_releases("v2.22.1", "EssentialsX-2.22.1.jar", &all),
            Some("EssentialsX-*.jar".to_owned())
        );
    }

    #[test]
    fn a_name_without_the_tag_stays_pinned() {
        let all = names(&["a.jar", "b.jar"]);

        assert_eq!(pattern_across_releases("v1", "a.jar", &all), None);
    }
}
