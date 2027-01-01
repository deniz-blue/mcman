use async_trait::async_trait;
use glob::Pattern;
use mcman_api::github::{GitHubRelease, GitHubRepository};
use mcman_edit::ReleaseFile;
use mcman_model::{
    addons::{
        github::{GitHubAddon, RepositoryName},
        AddonSource,
    },
    version::exact_version,
};
use mcman_resolve::context::AppContext;
use miette::{miette, IntoDiagnostic, Result};
use url::Url;

use crate::{
    describe::DescribeAddon,
    find::{FindRequest, GitHubListing, NextStep, SearchResult, RESULTS},
    project_page::{Licence, PageLink, ProjectPage},
    providers::{day_of, ListedChannel, PublishedProject, PublishedRelease},
};

const CHECKSUM_FILES: [&str; 5] = [".asc", ".md5", ".sha1", ".sha256", ".sha512"];
const RELEASES_LISTED: usize = 30;

fn releases_of_repository(repository: RepositoryName) -> SearchResult {
    SearchResult::new(
        repository.to_string(),
        NextStep::Open(GitHubListing::Releases(GitHubAddon::latest_of(repository))),
    )
}

pub(crate) async fn search(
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

fn installable(release: &GitHubRelease) -> Vec<String> {
    let mut names = asset_names(release);
    names.retain(|name| is_installable(name));

    names
}

pub(crate) async fn releases(
    ctx: &AppContext,
    repository: &RepositoryName,
) -> Result<Vec<SearchResult>> {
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

pub(crate) fn assets(release: &GitHubAddon, is_latest: bool, all: &[String]) -> Vec<SearchResult> {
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

impl From<GitHubRepository> for PublishedProject {
    fn from(repository: GitHubRepository) -> Self {
        let page = repository.page_url();
        let issues = repository.has_issues.then(|| format!("{page}/issues"));
        let links = [
            ("page", Some(page.clone())),
            ("homepage", repository.homepage.clone()),
            ("issues", issues),
        ]
        .into_iter()
        .filter_map(|(label, url)| {
            Some(PageLink {
                label: label.to_owned(),
                url: url.filter(|url| !url.is_empty())?,
            })
        })
        .collect();
        let licence = repository.license.map(|license| Licence {
            name: license
                .spdx_id
                .filter(|id| id != "NOASSERTION")
                .unwrap_or(license.name),
            url: None,
        });
        let title = repository
            .full_name
            .rsplit_once('/')
            .map_or(repository.full_name.as_str(), |(_, name)| name)
            .to_owned();
        let (authors, icon) = match repository.owner {
            Some(owner) => (vec![owner.login], owner.avatar_url),
            None => (Vec::new(), None),
        };
        let raw = format!(
            "https://raw.githubusercontent.com/{}/HEAD/",
            repository.full_name
        );

        PublishedProject {
            page: Url::parse(&page).ok(),
            links,
            licence,
            title,
            authors,
            icon,
            id: repository.full_name.clone(),
            slug: repository.full_name,
            summary: repository.description.unwrap_or_default(),
            follows: Some(repository.stargazers_count),
            categories: repository.topics,
            relative_links_from: Some(format!("{page}/blob/HEAD/")),
            relative_pictures_from: Some(raw),
            ..PublishedProject::default()
        }
    }
}

pub(crate) async fn page(ctx: &AppContext, named: &RepositoryName) -> Result<ProjectPage> {
    let (owner, name) = (named.owner(), named.name());
    let client = ctx.github();
    let repository = repository(ctx, named).await?;
    let (readme, releases) =
        futures::join!(client.readme(owner, name), client.releases(owner, name));
    let releases = releases.into_diagnostic()?.unwrap_or_default();
    let downloads = (releases.len() < RELEASES_LISTED).then(|| {
        releases
            .iter()
            .flat_map(|release| &release.assets)
            .map(|asset| asset.download_count)
            .sum()
    });

    Ok(ProjectPage {
        releases: releases
            .into_iter()
            .filter_map(release_with_files)
            .collect(),
        body: readme.into_diagnostic()?.unwrap_or_default(),
        project: PublishedProject {
            downloads,
            ..repository.into()
        },
    })
}

async fn repository(ctx: &AppContext, named: &RepositoryName) -> Result<GitHubRepository> {
    ctx.github()
        .repository(named.owner(), named.name())
        .await
        .into_diagnostic()?
        .ok_or_else(|| miette!("GitHub has no repository `{named}`"))
}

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
            channel: Some(channel),
            date: release.published_at.as_deref().and_then(day_of),
            changelog: release.body.unwrap_or_default(),
            page: release.html_url.and_then(|url| Url::parse(&url).ok()),
            ..Self::default()
        }
    }
}

fn release_with_files(release: GitHubRelease) -> Option<PublishedRelease> {
    if release.draft {
        return None;
    }
    let mut files = installable(&release).into_iter().filter_map(|file| {
        let asset = release.assets.iter().find(|asset| asset.name == file)?;

        Some(ReleaseFile {
            version_id: release.tag_name.clone(),
            version_number: release.tag_name.clone(),
            url: asset.browser_download_url.clone(),
            file_name: file,
            ..ReleaseFile::default()
        })
    });
    let first = files.next()?;
    let other_files = files.collect();

    Some(PublishedRelease {
        file: first,
        other_files,
        ..release.into()
    })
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
