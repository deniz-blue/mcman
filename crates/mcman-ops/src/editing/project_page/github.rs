use mcman_api::github::{GitHubRelease, GitHubRepository};
use mcman_edit::Release;
use miette::{miette, IntoDiagnostic, Result};

use crate::{
    context::AppContext,
    editing::{
        find::github::{client, installable, split},
        project_page::{Licence, PageLink, PageRelease, PageRequest, ProjectPage, ProjectSummary},
        DatedRelease,
    },
};

const RELEASES_LISTED: usize = 30;

pub(super) async fn project_page(ctx: &AppContext, request: &PageRequest) -> Result<ProjectPage> {
    let (owner, name) = split(&request.project)?;
    let client = client(ctx);
    let repository = repository(ctx, &request.project).await?;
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
        releases: releases.iter().filter_map(listed).collect(),
        body: readme.into_diagnostic()?.unwrap_or_default(),
        downloads,
        ..described(repository)
    })
}

pub(super) async fn project_summary(ctx: &AppContext, project: &str) -> Result<ProjectSummary> {
    let found = repository(ctx, project).await?;

    Ok(ProjectSummary {
        url: page_url(&found),
        icon: found.owner.and_then(|owner| owner.avatar_url),
        title: found.full_name,
        summary: found.description.unwrap_or_default(),
        client: None,
        server: None,
    })
}

async fn repository(ctx: &AppContext, project: &str) -> Result<GitHubRepository> {
    let (owner, name) = split(project)?;

    client(ctx)
        .repository(owner, name)
        .await
        .into_diagnostic()?
        .ok_or_else(|| miette!("GitHub has no repository `{project}`"))
}

fn page_url(repository: &GitHubRepository) -> String {
    format!("https://github.com/{}", repository.full_name)
}

fn described(repository: GitHubRepository) -> ProjectPage {
    let page = page_url(&repository);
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

    ProjectPage {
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
        ..ProjectPage::default()
    }
}

fn listed(release: &GitHubRelease) -> Option<PageRelease> {
    if release.draft {
        return None;
    }
    let mut files = installable(release).into_iter().filter_map(|file| {
        let asset = release.assets.iter().find(|asset| asset.name == file)?;

        Some(Release {
            version_id: release.tag_name.clone(),
            version_number: release.tag_name.clone(),
            url: asset.browser_download_url.clone(),
            file_name: file,
            sha512: String::new(),
        })
    });
    let first = files.next()?;

    Some(PageRelease {
        dated: DatedRelease {
            release: first,
            date: release
                .published_at
                .iter()
                .flat_map(|at| at.chars().take(10))
                .collect(),
            channel: match release.prerelease {
                true => "pre-release",
                false => "release",
            },
        },
        changelog: release.body.clone().unwrap_or_default(),
        dependencies: Vec::new(),
        minecraft: Vec::new(),
        loaders: Vec::new(),
        other_files: files.collect(),
    })
}
