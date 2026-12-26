use glob::Pattern;
use mcman_api::github::{GitHubClient, GitHubRelease};
use miette::{miette, IntoDiagnostic, Result};

use crate::{
    context::AppContext,
    editing::{
        find::{Drill, FindRequest, Found, Then, RESULTS},
        Candidate, Link,
    },
};

const CHECKSUM_FILES: [&str; 5] = [".asc", ".md5", ".sha1", ".sha256", ".sha512"];

pub(in crate::editing) fn client(ctx: &AppContext) -> GitHubClient {
    let token = ctx.credentials.github_token.clone();
    let http = match token {
        Some(_) => ctx.http.clone(),
        None => ctx.cached_http.clone(),
    };

    GitHubClient::with_base_url(http, &ctx.api_urls.github, token)
}

fn is_repository(text: &str) -> bool {
    let is_name = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    };

    text.split_once('/')
        .is_some_and(|(owner, name)| is_name(owner) && is_name(name))
}

fn repository(name: &str) -> Found {
    Found::new(
        name,
        Then::Open(Drill::Releases {
            repository: name.to_owned(),
        }),
    )
}

pub async fn find(
    ctx: &AppContext,
    request: &FindRequest,
    link: Option<Link>,
) -> Result<Vec<Found>> {
    let text = request.text.trim();

    match link {
        Some(Link::GitHub {
            repository,
            tag: Some(tag),
            asset,
        }) => return tagged(ctx, &repository, &tag, asset).await,
        Some(Link::GitHub {
            repository: name, ..
        }) => return Ok(vec![repository(&name)]),
        _ if is_repository(text) => return Ok(vec![repository(text)]),
        _ if text.is_empty() => return Ok(Vec::new()),
        _ => {}
    }

    let found = client(ctx)
        .search_repositories(text, RESULTS)
        .await
        .into_diagnostic()?;

    Ok(found
        .into_iter()
        .map(|found| {
            repository(&found.full_name)
                .pictured(found.owner.and_then(|owner| owner.avatar_url))
                .described(found.description.unwrap_or_default())
                .noted(format!("★ {}", found.stargazers_count))
        })
        .collect())
}

pub(in crate::editing) fn split(repository: &str) -> Result<(&str, &str)> {
    repository
        .split_once('/')
        .ok_or_else(|| miette!("`{repository}` is not owner/repository"))
}

async fn tagged(
    ctx: &AppContext,
    repository: &str,
    tag: &str,
    asset: Option<String>,
) -> Result<Vec<Found>> {
    let (owner, name) = split(repository)?;
    let release = client(ctx)
        .release_by_tag(owner, name, tag)
        .await
        .into_diagnostic()?
        .ok_or_else(|| miette!("{repository} has no release `{tag}`"))?;
    let names = asset_names(&release);

    Ok(match asset {
        Some(asset) if installable(&release).contains(&asset) => {
            vec![picked(repository, tag, false, &names, &asset)]
        }
        _ => assets(repository, tag, false, &names),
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

pub(in crate::editing) fn installable(release: &GitHubRelease) -> Vec<String> {
    let mut names = asset_names(release);
    names.retain(|name| is_installable(name));

    names
}

pub async fn releases(ctx: &AppContext, repository: &str) -> Result<Vec<Found>> {
    let (owner, name) = split(repository)?;
    let releases = client(ctx)
        .releases(owner, name)
        .await
        .into_diagnostic()?
        .ok_or_else(|| miette!("GitHub has no repository `{repository}`"))?;

    let listed = listed(repository, &releases);
    if listed.is_empty() {
        return Err(miette!("no release of {repository} has files to download"));
    }

    Ok(listed)
}

fn listed(repository: &str, releases: &[GitHubRelease]) -> Vec<Found> {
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
                (1, [_]) => Then::Add(Candidate::GitHub {
                    repository: repository.to_owned(),
                    tag: (!is_latest).then(|| tag.clone()),
                    asset: None,
                }),
                _ => Then::Open(Drill::Assets {
                    repository: repository.to_owned(),
                    tag: tag.clone(),
                    is_latest,
                    assets: asset_names(release),
                }),
            };
            let date: String = release
                .published_at
                .iter()
                .flat_map(|at| at.chars().take(10))
                .collect();
            let channel = match (is_latest, release.prerelease) {
                (true, _) => "  latest",
                (_, true) => "  pre-release",
                _ => "",
            };

            Found::new(tag, then).noted(format!("{date}{channel}"))
        })
        .collect()
}

pub fn assets(repository: &str, tag: &str, is_latest: bool, all: &[String]) -> Vec<Found> {
    all.iter()
        .filter(|name| is_installable(name))
        .map(|name| picked(repository, tag, is_latest, all, name))
        .collect()
}

fn picked(repository: &str, tag: &str, is_latest: bool, all: &[String], name: &str) -> Found {
    let floating = is_latest
        .then(|| pattern_across_releases(tag, name, all))
        .flatten();
    let tag = floating.is_none().then(|| tag.to_owned());
    let asset = match (all.len(), floating) {
        (1, _) => None,
        (_, Some(pattern)) => Some(pattern),
        (_, None) => Some(Pattern::escape(name)),
    };

    Found::new(
        name,
        Then::Add(Candidate::GitHub {
            repository: repository.to_owned(),
            tag,
            asset,
        }),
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
