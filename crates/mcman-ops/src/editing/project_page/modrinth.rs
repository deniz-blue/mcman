use std::collections::HashMap;

use mcman_api::modrinth::{
    ModrinthClient, ModrinthDependencyType, ModrinthProjectDetails, ModrinthProjectId,
    ModrinthSideSupport, ModrinthVersion, ModrinthVersionQuery,
};
use miette::{miette, IntoDiagnostic, Result};

use crate::{
    context::AppContext,
    editing::{
        describe::Support,
        project_page::{
            Dependency, Licence, Need, PageLink, PageRelease, PageRequest, Picture, ProjectPage,
        },
        releases::dated_release,
    },
    resolve::modrinth_projects::fetch_projects,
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
        client.versions(&id, &query),
    );
    let project = project?;
    let versions = versions.into_diagnostic()?.unwrap_or_default();
    let titles = dependency_titles(&client, &versions).await?;
    let mut members = members.unwrap_or_default();
    members.sort_by_key(|member| member.role != "Owner");

    Ok(ProjectPage {
        authors: members
            .into_iter()
            .map(|member| member.user.username)
            .collect(),
        releases: releases(&versions, &titles),
        ..project.into()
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

fn releases(versions: &[ModrinthVersion], titles: &HashMap<String, String>) -> Vec<PageRelease> {
    versions
        .iter()
        .filter_map(|version| {
            let dependencies = version.dependencies.iter().filter_map(|wanted| {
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
                dated: dated_release(version)?,
                changelog: version.changelog.clone().unwrap_or_default(),
                dependencies: dependencies.collect(),
                minecraft: version.game_versions.clone(),
                loaders: version.loaders.clone(),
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

pub(in crate::editing) fn support(side: ModrinthSideSupport) -> Option<Support> {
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

impl From<ModrinthProjectDetails> for ProjectPage {
    fn from(project: ModrinthProjectDetails) -> Self {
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
}
