use std::collections::HashMap;

use async_trait::async_trait;
use mcman_api::modrinth::{
    ModrinthClient, ModrinthDependencyType, ModrinthProject, ModrinthProjectDetails,
    ModrinthProjectId, ModrinthProjectType, ModrinthSearch, ModrinthSearchHit, ModrinthSideSupport,
    ModrinthVersion, ModrinthVersionId, ModrinthVersionQuery, ModrinthVersionType,
};
use mcman_edit::ReleaseFile;
use mcman_model::{
    addons::{modrinth::ModrinthAddon, version_request::VersionRequest, AddonSource},
    project_kind::ProjectKind,
    version::exact_version,
};
use mcman_resolve::{
    addon::modrinth::select_version, context::AppContext, modrinth_projects::fetch_projects,
};
use miette::{miette, IntoDiagnostic, Result};

use crate::{
    describe::{DescribeAddon, Support},
    find::{FindRequest, NextStep, SearchResult, RESULTS},
    project_page::{Licence, Need, PageLink, PageRequest, Picture, ProjectDependency, ProjectPage},
    providers::{day_of, ListedChannel, PublishedProject, PublishedRelease},
};

impl TryFrom<ModrinthVersionType> for ListedChannel {
    type Error = ModrinthVersionType;

    fn try_from(kind: ModrinthVersionType) -> std::result::Result<Self, Self::Error> {
        match kind {
            ModrinthVersionType::Release => Ok(Self::Release),
            ModrinthVersionType::Beta => Ok(Self::Beta),
            ModrinthVersionType::Alpha => Ok(Self::Alpha),
            ModrinthVersionType::Unknown => Err(kind),
        }
    }
}

fn add_project(slug: String, version: Option<String>) -> NextStep {
    NextStep::Add(AddonSource::Modrinth(ModrinthAddon::new(slug, version)))
}

pub(crate) async fn search(
    ctx: &AppContext,
    request: &FindRequest,
    written: Option<AddonSource>,
) -> Result<Vec<SearchResult>> {
    let client = ctx.modrinth();

    if let Some(AddonSource::Modrinth(ModrinthAddon {
        id: project,
        version,
        ..
    })) = written
    {
        let id = ModrinthProjectId(project.clone());
        let found = ctx
            .modrinth_projects
            .project(&client, &id)
            .await
            .into_diagnostic()?
            .ok_or_else(|| miette!("Modrinth has no project `{project}`"))?;
        let note = version.clone().unwrap_or_default();

        return Ok(vec![SearchResult::new(
            found.title,
            add_project(found.slug, version),
        )
        .with_description(found.description)
        .with_note(note)
        .with_icon(found.icon_url)]);
    }

    let hits = client.search(&search_of(request)).await.into_diagnostic()?;

    Ok(hits.into_iter().map(found_hit).collect())
}

fn found_hit(hit: ModrinthSearchHit) -> SearchResult {
    let next_step = add_project(hit.slug, None);
    let project = PublishedProject {
        title: hit.title,
        summary: hit.description,
        icon: hit.icon_url,
        downloads: Some(hit.downloads),
        ..PublishedProject::default()
    };

    SearchResult::of(project, next_step)
}

fn search_of(request: &FindRequest) -> ModrinthSearch {
    let header = &request.header;
    let project_type = request.kind.map(|kind| match kind {
        ProjectKind::Mod | ProjectKind::DataPack => ModrinthProjectType::Mod,
        ProjectKind::Plugin => ModrinthProjectType::Plugin,
        ProjectKind::ResourcePack => ModrinthProjectType::ResourcePack,
        ProjectKind::Shader => ModrinthProjectType::Shader,
    });
    let loaders = match request.kind {
        Some(ProjectKind::ResourcePack | ProjectKind::Shader) => Vec::new(),
        Some(kind) => kind.loaders(&header.loaders),
        None => header.loaders.clone(),
    };

    ModrinthSearch {
        text: request.text.trim().to_owned(),
        project_type,
        loaders,
        game_versions: header.minecraft().map(str::to_owned).into_iter().collect(),
        limit: RESULTS,
    }
}

pub(crate) async fn page(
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

pub(crate) fn release_of(version: &ModrinthVersion) -> Option<ReleaseFile> {
    let file = version.primary_file()?;

    Some(ReleaseFile {
        version_id: version.id.0.clone(),
        version_number: version.version_number.clone(),
        file_name: file.filename.clone(),
        url: file.url.clone(),
        sha512: file.hashes.sha512.clone(),
        sha1: file.hashes.sha1.clone(),
        size: Some(file.size),
    })
}

pub(crate) async fn compatible_versions(
    ctx: &AppContext,
    project: &str,
    written_loader: Option<&str>,
    otherwise: Vec<String>,
    minecraft: Option<&str>,
) -> Result<Vec<ModrinthVersion>> {
    let client = ctx.modrinth();
    let id = ModrinthProjectId(project.to_owned());
    let loaders = ctx
        .modrinth_projects
        .loaders_to_filter_by(&client, &id, written_loader, otherwise)
        .await
        .into_diagnostic()?;
    let query = ModrinthVersionQuery {
        loaders,
        game_versions: minecraft.map(str::to_owned).into_iter().collect(),
        featured: None,
    };
    let versions = client.versions(&id, &query).await.into_diagnostic()?;

    Ok(versions.unwrap_or_default())
}

pub async fn releases_of(
    ctx: &AppContext,
    project: &str,
    written_loader: Option<&str>,
    otherwise: Vec<String>,
    minecraft: Option<&str>,
) -> Result<Vec<PublishedRelease>> {
    let versions = compatible_versions(ctx, project, written_loader, otherwise, minecraft).await?;

    Ok(versions.iter().filter_map(listed_release).collect())
}

pub async fn release_taken(
    ctx: &AppContext,
    project: &str,
    written_loader: Option<&str>,
    otherwise: Vec<String>,
    minecraft: Option<&str>,
    request: VersionRequest<'_>,
) -> Result<Option<PublishedRelease>> {
    let versions = compatible_versions(ctx, project, written_loader, otherwise, minecraft).await?;

    Ok(select_version(&versions, request).and_then(listed_release))
}

fn listed_release(version: &ModrinthVersion) -> Option<PublishedRelease> {
    Some(PublishedRelease {
        file: release_of(version)?,
        date: day_of(&version.date_published),
        channel: Some(
            version
                .version_type
                .try_into()
                .unwrap_or(ListedChannel::Alpha),
        ),
        ..PublishedRelease::default()
    })
}

impl From<ModrinthProject> for PublishedProject {
    fn from(project: ModrinthProject) -> Self {
        Self {
            page: ModrinthAddon::new(&project.slug, None).page(),
            title: project.title,
            summary: project.description,
            icon: project.icon_url.filter(|url| !url.is_empty()),
            downloads: project.downloads,
            client: support(project.client_side),
            server: support(project.server_side),
            ..Self::default()
        }
    }
}

impl From<ModrinthVersion> for PublishedRelease {
    fn from(version: ModrinthVersion) -> Self {
        Self {
            page: ModrinthAddon::new(&version.project_id.0, Some(version.id.0.clone()))
                .version_page(),
            file: ReleaseFile {
                version_id: version.id.0,
                version_number: version.version_number,
                ..ReleaseFile::default()
            },
            channel: version.version_type.try_into().ok(),
            date: day_of(&version.date_published),
            changelog: version.changelog.unwrap_or_default(),
            ..Self::default()
        }
    }
}

async fn version_pinned(
    ctx: &AppContext,
    addon: &ModrinthAddon,
    pin: &str,
) -> Result<Option<ModrinthVersion>> {
    let id = ModrinthVersionId(pin.to_owned());
    if let Some(found) = ctx.modrinth().version(&id).await.into_diagnostic()? {
        return Ok(Some(found));
    }
    let written = addon.loader.as_deref();
    let versions = compatible_versions(ctx, &addon.id, written, Vec::new(), None).await?;
    let mut numbered = versions
        .into_iter()
        .filter(|version| version.version_number == pin);
    let only = numbered.next().filter(|_| numbered.next().is_none());

    Ok(only)
}

#[async_trait]
impl DescribeAddon for ModrinthAddon {
    async fn info(&self, ctx: &AppContext) -> Result<PublishedProject> {
        let id = ModrinthProjectId(self.id.clone());
        let found = ctx
            .modrinth_projects
            .project(&ctx.modrinth(), &id)
            .await
            .into_diagnostic()?;
        let project = found.ok_or_else(|| miette!("Modrinth has no project `{}`", self.id))?;

        Ok(project.into())
    }

    async fn version_info(&self, ctx: &AppContext) -> Result<Option<PublishedRelease>> {
        let Some(pin) = exact_version(self.version.as_deref()) else {
            return Ok(None);
        };
        let found = version_pinned(ctx, self, pin).await?;

        Ok(found.map(PublishedRelease::from))
    }
}

pub(crate) async fn cache_projects(ctx: &AppContext, addons: &[&ModrinthAddon]) -> Result<()> {
    let ids: Vec<ModrinthProjectId> = addons
        .iter()
        .map(|addon| ModrinthProjectId(addon.id.clone()))
        .collect();

    ctx.modrinth_projects
        .projects(&ctx.modrinth(), &ids)
        .await
        .map(drop)
        .into_diagnostic()
}
