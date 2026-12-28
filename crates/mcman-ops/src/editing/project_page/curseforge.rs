use std::collections::HashMap;

use futures::future::join_all;
use mcman_api::curseforge::{CurseForgeClient, CurseForgeFile, CurseForgeMod, CurseForgeRelation};
use mcman_edit::Release;
use miette::{miette, IntoDiagnostic, Result};

use crate::{
    context::AppContext,
    editing::{
        find::curseforge::{client, loader_type},
        project_page::{
            Dependency, Need, PageLink, PageRelease, PageRequest, Picture, ProjectPage,
        },
        DatedRelease, ListedChannel,
    },
};

const CHANGELOGS_FETCHED: usize = 10;
const LOADERS: [&str; 4] = ["forge", "neoforge", "fabric", "quilt"];

pub(super) async fn project_page(ctx: &AppContext, request: &PageRequest) -> Result<ProjectPage> {
    let client = client(ctx)?;
    let found = mod_named(&client, &request.project).await?;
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
        ..described(found)
    })
}

async fn mod_named(client: &CurseForgeClient, project: &str) -> Result<CurseForgeMod> {
    let found = client.mod_by_id_or_slug(project).await.into_diagnostic()?;

    found.ok_or_else(|| miette!("CurseForge has no project `{project}`"))
}

pub(in crate::editing) fn page_url(found: &CurseForgeMod) -> String {
    let written = found
        .links
        .as_ref()
        .and_then(|links| links.website_url.clone());

    written.unwrap_or_else(|| {
        format!(
            "https://www.curseforge.com/minecraft/mc-mods/{}",
            found.slug
        )
    })
}

pub(in crate::editing) fn version_name(file: &CurseForgeFile) -> &str {
    match file.display_name.is_empty() {
        true => &file.file_name,
        false => &file.display_name,
    }
}

pub(in crate::editing) fn icon(found: &CurseForgeMod) -> Option<&str> {
    let logo = found.logo.as_ref()?;

    Some(logo.thumbnail_url.as_deref().unwrap_or(&logo.url))
}

fn links(found: &CurseForgeMod) -> Vec<PageLink> {
    let written = found.links.as_ref();
    let fixed = [
        ("page", Some(page_url(found))),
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

fn described(found: CurseForgeMod) -> ProjectPage {
    ProjectPage {
        links: links(&found),
        icon: icon(&found).map(str::to_owned),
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
        ..ProjectPage::default()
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
) -> Vec<PageRelease> {
    let mut changelogs = changelogs.into_iter();

    files
        .iter()
        .map(|file| {
            let dependencies = file.dependencies.iter().filter_map(|wanted| {
                let project = wanted.mod_id.to_string();
                let title = titles.get(&wanted.mod_id).unwrap_or(&project).clone();

                Some(Dependency {
                    need: need(wanted.relation_type)?,
                    project,
                    title,
                })
            });
            PageRelease {
                dated: DatedRelease {
                    release: Release {
                        version_id: file.id.to_string(),
                        version_number: version_name(file).to_owned(),
                        file_name: file.file_name.clone(),
                        url: file.download_url.clone().unwrap_or_default(),
                        sha512: String::new(),
                        sha1: String::new(),
                        size: None,
                    },
                    date: file.file_date.chars().take(10).collect(),
                    channel: file.release_type.try_into().unwrap_or(ListedChannel::Alpha),
                },
                changelog: changelogs.next().unwrap_or_default(),
                dependencies: dependencies.collect(),
                minecraft: minecraft_versions_of(file),
                loaders: loaders_of(file),
                other_files: Vec::new(),
            }
        })
        .collect()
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
