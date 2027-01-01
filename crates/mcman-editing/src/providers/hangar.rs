use async_trait::async_trait;
use mcman_api::hangar::{HangarClient, HangarPlatform, HangarProject, HangarVersion};
use mcman_edit::ReleaseFile;
use mcman_model::{
    addons::{hangar::HangarAddon, AddonSource},
    version::exact_version,
};
use miette::{miette, IntoDiagnostic, Result};
use url::Url;

use crate::{
    describe::DescribeAddon,
    find::{FindRequest, NextStep, SearchResult, RESULTS},
    project_page::{Licence, Need, PageLink, PageRequest, ProjectDependency, ProjectPage},
    providers::{day_of, ListedChannel, PublishedProject, PublishedRelease},
};
use mcman_resolve::context::AppContext;

fn platform_of(loaders: &[String]) -> HangarPlatform {
    let has = |name: &str| loaders.iter().any(|loader| loader == name);

    match () {
        () if has("velocity") => HangarPlatform::Velocity,
        () if has("bungeecord") || has("waterfall") => HangarPlatform::Waterfall,
        () => HangarPlatform::Paper,
    }
}

fn minecraft_on(platform: HangarPlatform, minecraft: Option<&str>) -> Option<&str> {
    minecraft.filter(|_| platform == HangarPlatform::Paper)
}

async fn named(client: &HangarClient, project: &str) -> Result<HangarProject> {
    client
        .project(project)
        .await
        .into_diagnostic()?
        .ok_or_else(|| miette!("Hangar has no project `{project}`"))
}

pub(crate) async fn search(
    ctx: &AppContext,
    request: &FindRequest,
    written: Option<AddonSource>,
) -> Result<Vec<SearchResult>> {
    let client = ctx.hangar();

    if let Some(AddonSource::Hangar(HangarAddon { project, version })) = written {
        return Ok(vec![found(named(&client, &project).await?, version)]);
    }

    let platform = platform_of(&request.header.loaders);
    let minecraft = minecraft_on(platform, request.header.minecraft());
    let projects = client
        .search(request.text.trim(), platform, minecraft, RESULTS)
        .await
        .into_diagnostic()?;

    Ok(projects
        .into_iter()
        .map(|project| found(project, None))
        .collect())
}

fn found(project: HangarProject, version: Option<String>) -> SearchResult {
    let addon = AddonSource::Hangar(HangarAddon {
        project: project.namespace.slug.clone(),
        version: version.clone(),
    });

    SearchResult::of(project.into(), NextStep::Add(addon)).with_note(version.unwrap_or_default())
}

pub(crate) async fn page(
    ctx: &AppContext,
    request: &PageRequest,
    project: &str,
) -> Result<ProjectPage> {
    let client = ctx.hangar();
    let project = named(&client, project).await?;
    let slug = &project.namespace.slug;
    let platform = platform_of(&request.loaders);
    let minecraft = minecraft_on(platform, request.minecraft.as_deref());
    let (body, versions) = futures::join!(
        client.main_page(slug),
        client.versions(slug, platform, minecraft),
    );
    let versions = versions.into_diagnostic()?.map(|page| page.result);

    Ok(ProjectPage {
        releases: versions
            .unwrap_or_default()
            .into_iter()
            .filter_map(|version| release_on(platform, version))
            .collect(),
        body: body.into_diagnostic()?.unwrap_or_default(),
        project: project.into(),
    })
}

impl From<HangarProject> for PublishedProject {
    fn from(project: HangarProject) -> Self {
        let page = project.page_url();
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

        PublishedProject {
            links,
            licence,
            page: Url::parse(&page).ok(),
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
            ..PublishedProject::default()
        }
    }
}

impl From<HangarVersion> for PublishedRelease {
    fn from(version: HangarVersion) -> Self {
        let channel = version.channel.map(|channel| match channel.name.as_str() {
            "Release" => ListedChannel::Release,
            "Beta" => ListedChannel::Beta,
            "Alpha" => ListedChannel::Alpha,
            "Snapshot" => ListedChannel::Snapshot,
            _ => ListedChannel::Named(channel.name),
        });

        Self {
            file: ReleaseFile {
                version_id: version.name.clone(),
                version_number: version.name,
                ..ReleaseFile::default()
            },
            date: day_of(&version.created_at),
            channel: Some(channel.unwrap_or(ListedChannel::Release)),
            changelog: version.description.unwrap_or_default(),
            ..Self::default()
        }
    }
}

fn release_on(platform: HangarPlatform, mut version: HangarVersion) -> Option<PublishedRelease> {
    let download = version.downloads.remove(&platform)?;
    let wanted = version.plugin_dependencies.remove(&platform);
    let minecraft = version
        .platform_dependencies
        .remove(&platform)
        .filter(|_| platform == HangarPlatform::Paper);
    let release = PublishedRelease::from(version);

    Some(PublishedRelease {
        file: ReleaseFile {
            file_name: download.file_info.map(|file| file.name).unwrap_or_default(),
            url: download
                .download_url
                .or(download.external_url)
                .unwrap_or_default(),
            ..release.file
        },
        channel: release.channel.map(|channel| match channel {
            ListedChannel::Named(_) => ListedChannel::PreRelease,
            known => known,
        }),
        minecraft: minecraft.unwrap_or_default(),
        loaders: vec![platform.name().to_lowercase()],
        dependencies: wanted
            .into_iter()
            .flatten()
            .filter(|wanted| wanted.project_id.is_some())
            .map(|wanted| ProjectDependency {
                project: wanted.name.clone(),
                title: wanted.name,
                need: if wanted.required {
                    Need::Required
                } else {
                    Need::Optional
                },
            })
            .collect(),
        ..release
    })
}

#[async_trait]
impl DescribeAddon for HangarAddon {
    async fn info(&self, ctx: &AppContext) -> Result<PublishedProject> {
        Ok(named(&ctx.hangar(), &self.project).await?.into())
    }

    async fn version_info(&self, ctx: &AppContext) -> Result<Option<PublishedRelease>> {
        let Some(version) = exact_version(self.version.as_deref()) else {
            return Ok(None);
        };
        let found = ctx
            .hangar()
            .version(&self.project, version)
            .await
            .into_diagnostic()?;

        Ok(found.map(PublishedRelease::from))
    }
}
