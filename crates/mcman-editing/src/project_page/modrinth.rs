use std::collections::HashMap;

use mcman_api::modrinth::{
    ModrinthClient, ModrinthDependencyType, ModrinthProjectDetails, ModrinthProjectId,
    ModrinthSideSupport, ModrinthVersion,
};
use mcman_model::addons::modrinth::ModrinthAddon;
use miette::{miette, IntoDiagnostic, Result};

use crate::{
    describe::Support,
    project_page::{Licence, Need, PageLink, PageRequest, Picture, ProjectDependency, ProjectPage},
    providers::{PublishedProject, PublishedRelease},
    releases::{compatible_versions, listed_release},
};
use mcman_resolve::{context::AppContext, modrinth_projects::fetch_projects};

pub(super) async fn project_page(
    ctx: &AppContext,
    request: &PageRequest,
    project: &str,
) -> Result<ProjectPage> {
    let client = ctx.modrinth();
    let id = ModrinthProjectId(project.to_owned());
    let (project, members, versions) = futures::join!(
        details(&client, project),
        client.members(&id),
        compatible_versions(
            ctx,
            project,
            request.written_loader.as_deref(),
            request.loaders.clone(),
            request.minecraft.as_deref(),
        ),
    );
    let mut project = project?;
    let versions = versions?;
    let titles = dependency_titles(&client, &versions).await?;
    let mut members = members.unwrap_or_default();
    members.sort_by_key(|member| member.role != "Owner");

    Ok(ProjectPage {
        releases: releases(&versions, &titles),
        body: std::mem::take(&mut project.body),
        project: PublishedProject {
            authors: members
                .into_iter()
                .map(|member| member.user.username)
                .collect(),
            ..project.into()
        },
    })
}

async fn details(client: &ModrinthClient, project: &str) -> Result<ModrinthProjectDetails> {
    client
        .project_details(&ModrinthProjectId(project.to_owned()))
        .await
        .into_diagnostic()?
        .ok_or_else(|| miette!("Modrinth has no project `{project}`"))
}

async fn dependency_titles(
    client: &ModrinthClient,
    versions: &[ModrinthVersion],
) -> Result<HashMap<String, String>> {
    let mut ids: Vec<ModrinthProjectId> = versions
        .iter()
        .flat_map(|version| &version.dependencies)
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
    versions: &[ModrinthVersion],
    titles: &HashMap<String, String>,
) -> Vec<PublishedRelease> {
    versions
        .iter()
        .filter_map(|version| {
            let dependencies = version.dependencies.iter().filter_map(|wanted| {
                let project = wanted.project_id.as_ref()?.0.clone();
                let need = need(wanted.dependency_type)?;
                let title = titles.get(&project).unwrap_or(&project).clone();

                Some(ProjectDependency {
                    project,
                    title,
                    need,
                })
            });

            Some(PublishedRelease {
                changelog: version.changelog.clone().unwrap_or_default(),
                dependencies: dependencies.collect(),
                minecraft: version.game_versions.clone(),
                loaders: version.loaders.clone(),
                ..listed_release(version)?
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

pub(crate) fn support(side: ModrinthSideSupport) -> Option<Support> {
    match side {
        ModrinthSideSupport::Required => Some(Support::Required),
        ModrinthSideSupport::Optional => Some(Support::Optional),
        ModrinthSideSupport::Unsupported => Some(Support::Unsupported),
        ModrinthSideSupport::Unknown => None,
    }
}

fn links(project: &ModrinthProjectDetails) -> Vec<PageLink> {
    let fixed = [
        ("page", Some(project.page_url())),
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

impl From<ModrinthProjectDetails> for PublishedProject {
    fn from(project: ModrinthProjectDetails) -> Self {
        let mut gallery = project.gallery.clone();
        gallery.sort_by_key(|image| (!image.featured, image.ordering));

        PublishedProject {
            page: ModrinthAddon::new(&project.slug, None).page(),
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
            ..PublishedProject::default()
        }
    }
}
