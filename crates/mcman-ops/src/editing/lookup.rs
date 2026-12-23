use std::collections::{BTreeMap, HashMap};

use futures::{stream, StreamExt};
use mcman_api::modrinth::{
    ModrinthClient, ModrinthFileUpdates, ModrinthProject, ModrinthProjectId, ModrinthVersion,
    ModrinthVersionId, ModrinthVersionType,
};
use mcman_edit::{Entry, EntryId, PackHeader, Release};
use mcman_model::addons::version_request::VersionRequest;
use miette::{IntoDiagnostic, Result};

use crate::{
    context::{AppContext, CONCURRENCY},
    editing::{
        additions::required_by,
        project_kind::ProjectKind,
        releases::{compatible_versions, release_of},
    },
    resolve::{addon::modrinth::select_version, fetch_projects, IDS_PER_REQUEST},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectInfo {
    pub title: String,
    pub slug: String,
    pub project_id: String,
    pub icon: Option<String>,
    pub version_number: Option<String>,
    pub newest_matching: Option<String>,
    pub newer: Option<Release>,
    pub requires: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EntryKey {
    project: String,
    version_id: Option<String>,
    version: Option<String>,
    loader: Option<String>,
    folder: String,
    loaders_here: Vec<String>,
    minecraft_here: Option<String>,
}

impl EntryKey {
    pub fn of(entry: &Entry) -> Option<EntryKey> {
        let modrinth = entry.modrinth.as_ref()?;
        let here = entry.header_here.as_deref();

        Some(EntryKey {
            project: modrinth.project.clone(),
            version_id: modrinth.version_id.clone(),
            version: entry.version.clone(),
            loader: modrinth.loader.clone(),
            folder: entry.folder.clone(),
            loaders_here: here.map(|here| here.loaders.clone()).unwrap_or_default(),
            minecraft_here: here.and_then(|here| here.minecraft.clone()),
        })
    }
}

impl ProjectInfo {
    pub fn update_for(&self, entry: &Entry) -> Option<&Release> {
        self.newer
            .as_ref()
            .filter(|release| entry.version.as_deref() != Some(release.version_number.as_str()))
    }
}

pub type Projects = HashMap<EntryKey, ProjectInfo>;

struct Wanted<'a> {
    entry: &'a Entry,
    project: &'a str,
    loaders: Vec<String>,
    minecraft: Option<String>,
}

fn wanted<'a>(entries: &'a [Entry], header: &PackHeader, found: &mut Vec<Wanted<'a>>) {
    for entry in entries {
        if let Some(modrinth) = &entry.modrinth {
            let here = entry.header_here.as_deref().unwrap_or(header);
            let loaders = match &modrinth.loader {
                Some(loader) => vec![loader.clone()],
                None => ProjectKind::in_folder(&entry.folder, &here.loaders).loaders(&here.loaders),
            };

            found.push(Wanted {
                entry,
                project: &modrinth.project,
                loaders,
                minecraft: here.minecraft.clone(),
            });
        }
        wanted(&entry.children, header, found);
    }
}

pub async fn look_up(ctx: &AppContext, header: &PackHeader, entries: &[Entry]) -> Result<Projects> {
    let client = ctx.modrinth();
    let mut found = Vec::new();
    wanted(entries, header, &mut found);

    let ids: Vec<ModrinthProjectId> = found
        .iter()
        .map(|wanted| ModrinthProjectId(wanted.project.to_owned()))
        .collect();
    let projects = fetch_projects(&client, &ids).await.into_diagnostic()?;
    let held = held_versions(&client, &found).await?;
    let mut newest = newest_by_hash(&client, &found, &held).await?;
    newest.extend(newest_by_project(ctx, &found, &held).await?);
    let mut floating = newest_matching(ctx, &found, &held).await?;

    Ok(found
        .iter()
        .filter_map(|wanted| {
            let project = project_named(&projects, wanted.project)?;
            let current = current_of(wanted, &held);
            let mut info = describe(project, current, newest.get(&wanted.entry.id));
            info.newest_matching = floating.remove(&wanted.entry.id);

            Some((EntryKey::of(wanted.entry)?, info))
        })
        .collect())
}

fn project_named<'a>(projects: &'a [ModrinthProject], name: &str) -> Option<&'a ModrinthProject> {
    projects
        .iter()
        .find(|project| project.id.as_str() == name || project.slug == name)
}

async fn held_versions(
    client: &ModrinthClient,
    wanted: &[Wanted<'_>],
) -> Result<Vec<ModrinthVersion>> {
    let ids: Vec<ModrinthVersionId> = wanted
        .iter()
        .filter_map(|wanted| wanted.entry.modrinth.as_ref()?.version_id.clone())
        .map(ModrinthVersionId)
        .collect();
    let mut versions = Vec::new();

    for ids in ids.chunks(IDS_PER_REQUEST) {
        versions.extend(client.versions_by_id(ids).await.into_diagnostic()?);
    }

    Ok(versions)
}

fn current_of<'a>(wanted: &Wanted, held: &'a [ModrinthVersion]) -> Option<&'a ModrinthVersion> {
    let id = wanted.entry.modrinth.as_ref()?.version_id.as_ref()?;

    held.iter().find(|version| &version.id.0 == id)
}

fn describe(
    project: &ModrinthProject,
    current: Option<&ModrinthVersion>,
    newest: Option<&Newest>,
) -> ProjectInfo {
    let newer = newest.and_then(|newest| match current {
        Some(current) => (newest.version.id != current.id
            && newest.version.date_published > current.date_published)
            .then(|| release_of(&newest.version))?,
        None => newest
            .is_newer_than_pin
            .then(|| release_of(&newest.version))?,
    });

    ProjectInfo {
        title: project.title.clone(),
        slug: project.slug.clone(),
        project_id: project.id.to_string(),
        icon: project.icon_url.clone(),
        version_number: current.map(|version| version.version_number.clone()),
        newest_matching: None,
        newer,
        requires: current.into_iter().flat_map(required_by).collect(),
    }
}

struct Newest {
    version: ModrinthVersion,
    is_newer_than_pin: bool,
}

fn channels_from(current: Option<&ModrinthVersion>) -> Vec<ModrinthVersionType> {
    let floor = current.map_or(ModrinthVersionType::Release, |version| version.version_type);

    [
        ModrinthVersionType::Release,
        ModrinthVersionType::Beta,
        ModrinthVersionType::Alpha,
    ]
    .into_iter()
    .filter(|channel| channel.is_at_least(floor))
    .collect()
}

type Filters = (Vec<String>, Option<String>, usize);

async fn newest_by_hash(
    client: &ModrinthClient,
    wanted: &[Wanted<'_>],
    held: &[ModrinthVersion],
) -> Result<HashMap<EntryId, Newest>> {
    let mut groups: BTreeMap<Filters, Vec<(&Wanted, &String)>> = BTreeMap::new();

    for wanted in wanted {
        let modrinth = wanted.entry.modrinth.as_ref();
        if let Some(hash) = modrinth.and_then(|modrinth| modrinth.sha512.as_ref()) {
            let channels = channels_from(current_of(wanted, held)).len();
            let filters = (wanted.loaders.clone(), wanted.minecraft.clone(), channels);
            let group = groups.entry(filters);
            group.or_default().push((wanted, hash));
        }
    }
    let mut newest = HashMap::new();

    for ((loaders, minecraft, _), files) in groups {
        let request = ModrinthFileUpdates {
            hashes: files.iter().map(|(_, hash)| (*hash).clone()).collect(),
            algorithm: "sha512",
            loaders,
            game_versions: minecraft.into_iter().collect(),
            version_types: channels_from(current_of(files[0].0, held)),
        };
        let found = client
            .newest_versions_of_files(&request)
            .await
            .into_diagnostic()?;

        newest.extend(files.iter().filter_map(|(wanted, hash)| {
            let version = found.get(*hash)?.clone();
            let newest = Newest {
                version,
                is_newer_than_pin: false,
            };

            Some((wanted.entry.id.clone(), newest))
        }));
    }

    Ok(newest)
}

async fn newest_by_project(
    ctx: &AppContext,
    wanted: &[Wanted<'_>],
    held: &[ModrinthVersion],
) -> Result<HashMap<EntryId, Newest>> {
    let unhashed = wanted.iter().filter(|wanted| {
        let modrinth = wanted.entry.modrinth.as_ref();

        current_of(wanted, held).is_none() && wanted.entry.pinned
            || modrinth.is_some_and(|m| m.sha512.is_none() && m.version_id.is_some())
    });
    let asked: Vec<_> = unhashed
        .map(|wanted| async move {
            let minecraft = wanted.minecraft.as_deref();
            let loaders = wanted.loaders.clone();
            let versions = compatible_versions(ctx, wanted.project, loaders, minecraft).await?;

            Ok::<_, miette::Report>((wanted, versions))
        })
        .collect();
    let mut requests = stream::iter(asked).buffer_unordered(CONCURRENCY);
    let mut newest = HashMap::new();

    while let Some(answer) = requests.next().await {
        let (wanted, versions) = answer?;
        let pin = wanted.entry.version.as_deref();
        let release = versions
            .iter()
            .position(|version| version.version_type == ModrinthVersionType::Release);
        let pinned_at = versions.iter().position(|version| {
            pin.is_some_and(|pin| version.version_number == pin || version.id.0 == pin)
        });

        if let Some(release) = release {
            newest.insert(
                wanted.entry.id.clone(),
                Newest {
                    version: versions[release].clone(),
                    is_newer_than_pin: pinned_at.is_some_and(|pinned| release < pinned),
                },
            );
        }
    }

    Ok(newest)
}

async fn newest_matching(
    ctx: &AppContext,
    wanted: &[Wanted<'_>],
    held: &[ModrinthVersion],
) -> Result<HashMap<EntryId, String>> {
    let floating = wanted
        .iter()
        .filter(|wanted| wanted.entry.follows_newest && current_of(wanted, held).is_none());
    let asked: Vec<_> = floating
        .map(|wanted| async move {
            let minecraft = wanted.minecraft.as_deref();
            let loaders = wanted.loaders.clone();
            let versions = compatible_versions(ctx, wanted.project, loaders, minecraft).await?;
            let request = VersionRequest::of(wanted.entry.version.as_deref());
            let taken = select_version(&versions, request);

            Ok::<_, miette::Report>(taken.map(|version| (wanted, version.version_number.clone())))
        })
        .collect();
    let mut requests = stream::iter(asked).buffer_unordered(CONCURRENCY);
    let mut numbers = HashMap::new();

    while let Some(answer) = requests.next().await {
        if let Some((wanted, number)) = answer? {
            numbers.insert(wanted.entry.id.clone(), number);
        }
    }

    Ok(numbers)
}
