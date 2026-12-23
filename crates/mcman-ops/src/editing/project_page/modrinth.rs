use std::collections::HashMap;

use mcman_api::modrinth::{
    ModrinthClient, ModrinthDependencyType, ModrinthProjectDetails, ModrinthProjectId,
    ModrinthSideSupport, ModrinthVersionDetails, ModrinthVersionQuery,
};
use miette::{miette, IntoDiagnostic, Result};

use crate::{
    context::AppContext,
    editing::{
        project_page::{
            Dependency, Licence, Need, PageLink, PageRelease, PageRequest, Picture, ProjectPage,
            ProjectSummary, Support,
        },
        releases::dated_release,
    },
    resolve::fetch_projects,
};

pub(super) async fn project_page(ctx: &AppContext, request: &PageRequest) -> Result<ProjectPage> {
    let client = ctx.modrinth();
    let id = ModrinthProjectId(request.project.clone());
    let query = ModrinthVersionQuery {
        loaders: request.loaders.clone(),
        game_versions: request.minecraft.clone().into_iter().collect(),
        featured: None,
    };
    let (project, members, versions) = futures::join!(
        details(&client, &request.project),
        client.members(&id),
        client.version_details(&id, &query),
    );
    let project = project?;
    let versions = versions.into_diagnostic()?;
    let titles = dependency_titles(&client, &versions).await?;
    let mut members = members.unwrap_or_default();
    members.sort_by_key(|member| member.role != "Owner");

    Ok(ProjectPage {
        authors: members
            .into_iter()
            .map(|member| member.user.username)
            .collect(),
        releases: releases(&versions, &titles),
        ..described(project)
    })
}

pub(super) async fn project_summary(ctx: &AppContext, project: &str) -> Result<ProjectSummary> {
    let client = ctx.modrinth();
    let found = details(&client, project).await?;

    Ok(ProjectSummary {
        url: page_url(&found),
        title: found.title,
        summary: found.description,
        icon: found.icon_url,
        client: support(found.client_side),
        server: support(found.server_side),
    })
}

async fn details(client: &ModrinthClient, project: &str) -> Result<ModrinthProjectDetails> {
    client
        .project_details(&ModrinthProjectId(project.to_owned()))
        .await
        .into_diagnostic()?
        .ok_or_else(|| miette!("Modrinth has no project `{project}`"))
}

fn page_url(project: &ModrinthProjectDetails) -> String {
    format!(
        "https://modrinth.com/{}/{}",
        project.project_type, project.slug
    )
}

async fn dependency_titles(
    client: &ModrinthClient,
    versions: &[ModrinthVersionDetails],
) -> Result<HashMap<String, String>> {
    let mut ids: Vec<ModrinthProjectId> = versions
        .iter()
        .flat_map(|details| &details.version.dependencies)
        .filter_map(|dependency| dependency.project_id.clone())
        .collect();
    ids.sort_by(|a, b| a.0.cmp(&b.0));
    ids.dedup();
    let projects = fetch_projects(client, &ids).await.into_diagnostic()?;

    Ok(projects
        .into_iter()
        .map(|project| (project.id.0, project.title))
        .collect())
}

fn releases(
    versions: &[ModrinthVersionDetails],
    titles: &HashMap<String, String>,
) -> Vec<PageRelease> {
    versions
        .iter()
        .filter_map(|details| {
            let dependencies = details.version.dependencies.iter().filter_map(|wanted| {
                let project = wanted.project_id.as_ref()?.0.clone();
                let need = need(wanted.dependency_type)?;
                let title = titles.get(&project).unwrap_or(&project).clone();

                Some(Dependency {
                    project,
                    title,
                    need,
                })
            });

            Some(PageRelease {
                dated: dated_release(&details.version)?,
                changelog: details.changelog.clone().unwrap_or_default(),
                dependencies: dependencies.collect(),
                minecraft: details.version.game_versions.clone(),
                loaders: details.version.loaders.clone(),
                other_files: Vec::new(),
            })
        })
        .collect()
}

fn need(kind: ModrinthDependencyType) -> Option<Need> {
    match kind {
        ModrinthDependencyType::Required => Some(Need::Required),
        ModrinthDependencyType::Optional => Some(Need::Optional),
        ModrinthDependencyType::Incompatible => Some(Need::Incompatible),
        ModrinthDependencyType::Embedded => Some(Need::Included),
        ModrinthDependencyType::Unknown => None,
    }
}

fn support(side: ModrinthSideSupport) -> Option<Support> {
    match side {
        ModrinthSideSupport::Required => Some(Support::Required),
        ModrinthSideSupport::Optional => Some(Support::Optional),
        ModrinthSideSupport::Unsupported => Some(Support::Unsupported),
        ModrinthSideSupport::Unknown => None,
    }
}

fn links(project: &ModrinthProjectDetails) -> Vec<PageLink> {
    let fixed = [
        ("page", Some(page_url(project))),
        ("source", project.source_url.clone()),
        ("issues", project.issues_url.clone()),
        ("wiki", project.wiki_url.clone()),
        ("discord", project.discord_url.clone()),
    ];
    let donations = project
        .donation_urls
        .iter()
        .map(|link| (link.platform.as_str(), Some(link.url.clone())));

    fixed
        .into_iter()
        .chain(donations)
        .filter_map(|(label, url)| {
            Some(PageLink {
                label: label.to_lowercase(),
                url: url.filter(|url| !url.is_empty())?,
            })
        })
        .collect()
}

fn licence(project: &ModrinthProjectDetails) -> Option<Licence> {
    let license = &project.license;
    let name = match (
        license.id.strip_prefix("LicenseRef-"),
        license.name.as_str(),
    ) {
        (Some(own), "") => own.replace('-', " "),
        (Some(_), name) => name.to_owned(),
        (None, _) => license.id.clone(),
    };

    (!name.is_empty()).then_some(Licence {
        name,
        url: license.url.clone(),
    })
}

fn described(project: ModrinthProjectDetails) -> ProjectPage {
    let mut gallery = project.gallery.clone();
    gallery.sort_by_key(|image| (!image.featured, image.ordering));

    ProjectPage {
        links: links(&project),
        licence: licence(&project),
        gallery: gallery
            .into_iter()
            .map(|image| Picture {
                full_size_url: image.raw_url.unwrap_or_else(|| image.url.clone()),
                url: image.url,
                title: image.title.unwrap_or_default(),
                caption: image.description.unwrap_or_default(),
            })
            .collect(),
        categories: project
            .categories
            .into_iter()
            .chain(project.additional_categories)
            .collect(),
        id: project.id.0,
        slug: project.slug,
        title: project.title,
        summary: project.description,
        icon: project.icon_url,
        downloads: Some(project.downloads),
        follows: Some(project.followers),
        client: support(project.client_side),
        server: support(project.server_side),
        body: project.body,
        ..ProjectPage::default()
    }
}
