use std::collections::HashMap;

use async_trait::async_trait;
use futures::future::join_all;
use mcman_api::curseforge::{
    CurseForgeClass, CurseForgeClient, CurseForgeFile, CurseForgeMod, CurseForgeRelation,
    CurseForgeReleaseType, CurseForgeSearch,
};
use mcman_edit::ProjectVersion;
use mcman_model::{
    addons::{curseforge::CurseForgeAddon, AddonSource},
    lockfile::File,
    project_kind::ProjectKind,
    version::exact_version,
};
use mcman_resolve::{
    addon::curseforge::{checksums_of, class_of},
    context::AppContext,
};
use mcman_types::ModLoader;
use miette::{miette, IntoDiagnostic, Result};
use url::Url;

use crate::{
    describe::DescribeAddon,
    find::{FindRequest, NextStep, SearchResult, RESULTS},
    project_page::{Need, PageLink, PageRequest, Picture, ProjectDependency, ProjectPage},
    providers::{day_of, ListedChannel, PublishedProject, PublishedRelease},
};

const CHANGELOGS_FETCHED: usize = 10;
const LOADERS: [&str; 4] = ["forge", "neoforge", "fabric", "quilt"];

fn loader_type(loaders: &[String]) -> Option<ModLoader> {
    loaders.iter().find_map(|loader| loader.parse().ok())
}

fn client(ctx: &AppContext) -> Result<CurseForgeClient> {
    ctx.curseforge().ok_or_else(|| {
        miette!(
            "CurseForge needs an API key: set curseforge_api_key in mcman's config.toml, or CURSEFORGE_API_KEY"
        )
    })
}

pub(crate) async fn search(
    ctx: &AppContext,
    request: &FindRequest,
    written: Option<AddonSource>,
) -> Result<Vec<SearchResult>> {
    let client = client(ctx)?;
    let (slug, file) = match &written {
        Some(AddonSource::CurseForge(CurseForgeAddon {
            project: slug,
            version: file,
            ..
        })) => (Some(slug.as_str()), file.clone()),
        _ => (None, None),
    };
    let kind = request
        .kind
        .unwrap_or_else(|| ProjectKind::in_folder("", &request.header.loaders));
    let search = CurseForgeSearch {
        text: match slug {
            Some(_) => "",
            None => request.text.trim(),
        },
        slug,
        class_id: class_of(kind),
        game_version: request.header.minecraft().filter(|_| slug.is_none()),
        mod_loader_type: match kind {
            ProjectKind::Mod if slug.is_none() => loader_type(&request.header.loaders),
            _ => None,
        },
    };
    let hits = client.search(&search, RESULTS).await.into_diagnostic()?;

    Ok(hits
        .into_iter()
        .map(|hit| {
            let addon = AddonSource::CurseForge(CurseForgeAddon {
                project: hit.slug.clone(),
                version: file.clone(),
                channel: None,
            });

            SearchResult::of(hit.into(), NextStep::Add(addon))
        })
        .collect())
}

pub(crate) async fn page(
    ctx: &AppContext,
    request: &PageRequest,
    project: &str,
) -> Result<ProjectPage> {
    let client = client(ctx)?;
    let section = class_of(request.kind);
    let found = mod_named(&client, project, section).await?;
    let loader = loader_type(&request.loaders);
    let (description, files) = futures::join!(
        client.description(found.id),
        client.latest_files(found.id, request.minecraft.as_deref(), loader),
    );
    let files = files.into_diagnostic()?;
    let (titles, changelogs) = futures::join!(
        dependency_titles(&client, &files),
        changelogs(&client, found.id, &files),
    );

    Ok(ProjectPage {
        releases: releases(&files, changelogs, &titles?),
        body: description.into_diagnostic()?.unwrap_or_default(),
        project: found.into(),
    })
}

async fn mod_named(
    client: &CurseForgeClient,
    project: &str,
    section: CurseForgeClass,
) -> Result<CurseForgeMod> {
    let found = client.mod_by_id_or_slug(project, section).await;
    let found = found.into_diagnostic()?;

    found.ok_or_else(|| miette!("CurseForge has no project `{project}`"))
}

fn links(found: &CurseForgeMod) -> Vec<PageLink> {
    let written = found.links.as_ref();
    let fixed = [
        ("page", Some(found.page_url())),
        ("source", written.and_then(|links| links.source_url.clone())),
        ("issues", written.and_then(|links| links.issues_url.clone())),
        ("wiki", written.and_then(|links| links.wiki_url.clone())),
    ];

    fixed
        .into_iter()
        .filter_map(|(label, url)| {
            Some(PageLink {
                label: label.to_owned(),
                url: url.filter(|url| !url.is_empty())?,
            })
        })
        .collect()
}

impl From<CurseForgeMod> for PublishedProject {
    fn from(found: CurseForgeMod) -> Self {
        PublishedProject {
            page: Url::parse(&found.page_url()).ok(),
            links: links(&found),
            icon: found.icon_url().map(str::to_owned),
            id: found.id.to_string(),
            slug: found.slug,
            title: found.name,
            summary: found.summary,
            authors: found
                .authors
                .into_iter()
                .map(|author| author.name)
                .collect(),
            downloads: Some(found.download_count as u64),
            categories: found
                .categories
                .into_iter()
                .map(|category| category.name)
                .collect(),
            gallery: found
                .screenshots
                .into_iter()
                .map(|image| Picture {
                    url: image.url.clone(),
                    full_size_url: image.url,
                    title: image.title.unwrap_or_default(),
                    caption: image.description.unwrap_or_default(),
                })
                .collect(),
            relative_links_from: Some("https://www.curseforge.com/".to_owned()),
            ..PublishedProject::default()
        }
    }
}

async fn dependency_titles(
    client: &CurseForgeClient,
    files: &[CurseForgeFile],
) -> Result<HashMap<u64, String>> {
    let mut ids: Vec<u64> = files
        .iter()
        .flat_map(|file| &file.dependencies)
        .map(|dependency| dependency.mod_id)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let found = client.mods(&ids).await.into_diagnostic()?;

    Ok(found
        .into_iter()
        .map(|found| (found.id, found.name))
        .collect())
}

async fn changelogs(
    client: &CurseForgeClient,
    project: u64,
    files: &[CurseForgeFile],
) -> Vec<String> {
    let wanted = files.iter().take(CHANGELOGS_FETCHED);
    let found = join_all(wanted.map(|file| client.changelog(project, file.id))).await;

    found
        .into_iter()
        .map(|changelog| changelog.ok().flatten().unwrap_or_default())
        .collect()
}

fn releases(
    files: &[CurseForgeFile],
    changelogs: Vec<String>,
    titles: &HashMap<u64, String>,
) -> Vec<PublishedRelease> {
    let mut changelogs = changelogs.into_iter();

    files
        .iter()
        .map(|file| {
            let dependencies = file.dependencies.iter().filter_map(|wanted| {
                let project = wanted.mod_id.to_string();
                let title = titles.get(&wanted.mod_id).unwrap_or(&project).clone();

                Some(ProjectDependency {
                    need: need(wanted.relation_type)?,
                    project,
                    title,
                })
            });
            PublishedRelease {
                version: ProjectVersion {
                    id: file.id.to_string(),
                    number: file.name().to_owned(),
                    file: offered_file(file),
                },
                date: day_of(&file.file_date),
                channel: Some(file.release_type.try_into().unwrap_or(ListedChannel::Alpha)),
                changelog: changelogs.next().unwrap_or_default(),
                dependencies: dependencies.collect(),
                minecraft: minecraft_versions_of(file),
                loaders: loaders_of(file),
                ..PublishedRelease::default()
            }
        })
        .collect()
}

fn offered_file(file: &CurseForgeFile) -> Option<File> {
    let offered = File::offered(&file.file_name, file.download_url.clone())?;

    Some(File {
        checksums: checksums_of(file).ok()?,
        size: Some(file.file_length),
        ..offered
    })
}

fn minecraft_versions_of(file: &CurseForgeFile) -> Vec<String> {
    let starts_with_a_digit =
        |word: &&String| word.starts_with(|first: char| first.is_ascii_digit());

    file.game_versions
        .iter()
        .filter(starts_with_a_digit)
        .cloned()
        .collect()
}

fn loaders_of(file: &CurseForgeFile) -> Vec<String> {
    file.game_versions
        .iter()
        .map(|word| word.to_lowercase())
        .filter(|word| LOADERS.contains(&word.as_str()))
        .collect()
}

fn need(relation: CurseForgeRelation) -> Option<Need> {
    match relation {
        CurseForgeRelation::Embedded | CurseForgeRelation::Include => Some(Need::Included),
        CurseForgeRelation::Optional => Some(Need::Optional),
        CurseForgeRelation::Required => Some(Need::Required),
        CurseForgeRelation::Incompatible => Some(Need::Incompatible),
        CurseForgeRelation::Tool | CurseForgeRelation::Unknown(_) => None,
    }
}

impl TryFrom<CurseForgeReleaseType> for ListedChannel {
    type Error = CurseForgeReleaseType;

    fn try_from(kind: CurseForgeReleaseType) -> std::result::Result<Self, Self::Error> {
        match kind {
            CurseForgeReleaseType::Release => Ok(Self::Release),
            CurseForgeReleaseType::Beta => Ok(Self::Beta),
            CurseForgeReleaseType::Alpha => Ok(Self::Alpha),
            CurseForgeReleaseType::Unknown(_) => Err(kind),
        }
    }
}

impl From<CurseForgeFile> for PublishedRelease {
    fn from(file: CurseForgeFile) -> Self {
        Self {
            version: ProjectVersion {
                id: file.id.to_string(),
                number: file.name().to_owned(),
                file: None,
            },
            channel: file.release_type.try_into().ok(),
            date: day_of(&file.file_date),
            ..Self::default()
        }
    }
}

fn file_pinned(addon: &CurseForgeAddon) -> Option<u64> {
    exact_version(addon.version.as_deref())?.parse().ok()
}

#[async_trait]
impl DescribeAddon for CurseForgeAddon {
    async fn info(&self, ctx: &AppContext) -> Result<PublishedProject> {
        let client = client(ctx)?;
        let found = ctx
            .curseforge_projects
            .project(&client, &self.project)
            .await
            .into_diagnostic()?;
        let found = found.ok_or_else(|| miette!("CurseForge has no project `{}`", self.project))?;
        let project = PublishedProject::from(found);

        Ok(PublishedProject {
            downloads: project.downloads.filter(|count| *count > 0),
            ..project
        })
    }

    async fn version_info(&self, ctx: &AppContext) -> Result<Option<PublishedRelease>> {
        let Some(file) = file_pinned(self) else {
            return Ok(None);
        };
        let mut found = client(ctx)?.files_by_id(&[file]).await.into_diagnostic()?;

        Ok(found.remove(&file).map(PublishedRelease::from))
    }
}

pub(crate) async fn cache_projects(ctx: &AppContext, addons: &[&CurseForgeAddon]) -> Result<()> {
    let client = client(ctx)?;
    let pinned_files: HashMap<String, Option<u64>> = addons
        .iter()
        .map(|addon| (addon.project.clone(), file_pinned(addon)))
        .collect();

    ctx.curseforge_projects
        .cache_projects(&client, pinned_files)
        .await
        .into_diagnostic()
}
