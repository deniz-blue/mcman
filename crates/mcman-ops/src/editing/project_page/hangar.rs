use mcman_api::hangar::{HangarClient, HangarPlatform, HangarProject, HangarVersion};
use mcman_edit::Release;
use miette::{miette, IntoDiagnostic, Result};

use crate::{
    context::AppContext,
    editing::{
        find::hangar::platform_of,
        project_page::{
            Dependency, Licence, Need, PageLink, PageRelease, PageRequest, ProjectPage,
            ProjectSummary,
        },
        DatedRelease,
    },
};

pub(super) async fn project_page(ctx: &AppContext, request: &PageRequest) -> Result<ProjectPage> {
    let client = client(ctx);
    let project = named(&client, &request.project).await?;
    let slug = &project.namespace.slug;
    let platform = platform_of(&request.loaders);
    let minecraft = request
        .minecraft
        .as_deref()
        .filter(|_| platform == HangarPlatform::Paper);
    let (body, versions) = futures::join!(
        client.main_page(slug),
        client.versions(slug, platform, minecraft),
    );
    let versions = versions.into_diagnostic()?.map(|page| page.result);

    Ok(ProjectPage {
        releases: versions
            .unwrap_or_default()
            .into_iter()
            .filter_map(|version| release(version, platform))
            .collect(),
        body: body.into_diagnostic()?.unwrap_or_default(),
        ..described(project)
    })
}

pub(super) async fn project_summary(ctx: &AppContext, project: &str) -> Result<ProjectSummary> {
    let found = named(&client(ctx), project).await?;

    Ok(ProjectSummary {
        url: page_url(&found),
        title: found.name,
        summary: found.description,
        icon: found.avatar_url,
        client: None,
        server: None,
    })
}

fn client(ctx: &AppContext) -> HangarClient {
    HangarClient::with_base_url(ctx.cached_http.clone(), &ctx.api_urls.hangar)
}

async fn named(client: &HangarClient, project: &str) -> Result<HangarProject> {
    client
        .project(project)
        .await
        .into_diagnostic()?
        .ok_or_else(|| miette!("Hangar has no project `{project}`"))
}

fn page_url(project: &HangarProject) -> String {
    format!(
        "https://hangar.papermc.io/{}/{}",
        project.namespace.owner, project.namespace.slug
    )
}

fn described(project: HangarProject) -> ProjectPage {
    let page = page_url(&project);
    let settings = project.settings.as_ref();
    let written = settings
        .into_iter()
        .flat_map(|settings| &settings.links)
        .flat_map(|group| &group.links)
        .filter_map(|link| {
            Some(PageLink {
                label: link.name.to_lowercase(),
                url: link.url.clone().filter(|url| !url.is_empty())?,
            })
        });
    let links = std::iter::once(PageLink {
        label: "page".to_owned(),
        url: page.clone(),
    })
    .chain(written)
    .collect();
    let licence = settings
        .and_then(|settings| settings.license.as_ref())
        .and_then(|license| {
            Some(Licence {
                name: license.name.clone().filter(|name| !name.is_empty())?,
                url: license.url.clone(),
            })
        });

    ProjectPage {
        links,
        licence,
        id: project
            .id
            .map_or_else(|| project.namespace.slug.clone(), |id| id.to_string()),
        slug: project.namespace.slug,
        title: project.name,
        summary: project.description,
        authors: vec![project.namespace.owner],
        icon: project.avatar_url,
        downloads: Some(project.stats.downloads),
        follows: Some(project.stats.stars),
        categories: project
            .category
            .into_iter()
            .map(|category| category.replace('_', " "))
            .collect(),
        relative_links_from: Some(format!("{page}/")),
        relative_pictures_from: Some(format!("{page}/")),
        ..ProjectPage::default()
    }
}

fn release(version: HangarVersion, platform: HangarPlatform) -> Option<PageRelease> {
    let download = version.downloads.get(&platform)?;
    let channel = version
        .channel
        .as_ref()
        .map(|channel| channel.name.as_str());
    let dependencies = version
        .plugin_dependencies
        .get(&platform)
        .into_iter()
        .flatten()
        .filter(|wanted| wanted.project_id.is_some())
        .map(|wanted| Dependency {
            project: wanted.name.clone(),
            title: wanted.name.clone(),
            need: match wanted.required {
                true => Need::Required,
                false => Need::Optional,
            },
        })
        .collect();

    let minecraft = version
        .platform_dependencies
        .get(&platform)
        .filter(|_| platform == HangarPlatform::Paper)
        .cloned()
        .unwrap_or_default();

    Some(PageRelease {
        minecraft,
        loaders: vec![platform.name().to_lowercase()],
        other_files: Vec::new(),
        dated: DatedRelease {
            release: Release {
                version_id: version.name.clone(),
                version_number: version.name.clone(),
                file_name: download
                    .file_info
                    .as_ref()
                    .map(|file| file.name.clone())
                    .unwrap_or_default(),
                url: download
                    .download_url
                    .clone()
                    .or_else(|| download.external_url.clone())
                    .unwrap_or_default(),
                sha512: String::new(),
            },
            date: version.created_at.chars().take(10).collect(),
            channel: match channel.unwrap_or("Release") {
                "Release" => "release",
                "Beta" => "beta",
                "Alpha" => "alpha",
                "Snapshot" => "snapshot",
                _ => "pre-release",
            },
        },
        changelog: version.description.unwrap_or_default(),
        dependencies,
    })
}
