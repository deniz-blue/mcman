use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

use futures::{stream, StreamExt};
use mcman_api::modrinth::{
    ModrinthClient, ModrinthFileUpdates, ModrinthHashAlgorithm, ModrinthProject, ModrinthProjectId,
    ModrinthVersion, ModrinthVersionId, ModrinthVersionType,
};
use mcman_edit::{Entry, EntryId, PackHeader, ReleaseFile};
use mcman_model::addons::{
    channel::Channel, modrinth::ModrinthAddon, version_request::VersionRequest,
};
use miette::{IntoDiagnostic, Result};

use crate::{
    additions::required_by,
    releases::{compatible_versions, release_of},
};
use mcman_model::project_kind::ProjectKind;
use mcman_resolve::{
    addon::modrinth::{select_version, version_type_of},
    context::{AppContext, CONCURRENCY},
    error::ProviderError,
    modrinth_versions::fetch_versions,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectInfo {
    pub slug: String,
    pub project_id: String,
    pub version_number: Option<String>,
    pub latest_matching: Option<String>,
    pub why_no_version_matches: Option<String>,
    pub newer: Option<ReleaseFile>,
    pub requires: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EntryKey {
    project: String,
    version_id: Option<String>,
    version: Option<String>,
    channel: Option<Channel>,
    loader: Option<String>,
    folder: String,
    loaders_here: Vec<String>,
    minecraft_here: Option<String>,
}

impl EntryKey {
    pub fn of(entry: &Entry, here: Option<&PackHeader>) -> Option<EntryKey> {
        let modrinth = entry.modrinth()?;

        Some(EntryKey {
            project: modrinth.id.clone(),
            version_id: entry.modrinth_version_id().map(str::to_owned),
            version: entry.version().number().map(str::to_owned),
            channel: entry.channel(),
            loader: modrinth.loader.clone(),
            folder: entry.folder.clone(),
            loaders_here: here.map(|here| here.loaders.clone()).unwrap_or_default(),
            minecraft_here: here.and_then(|here| here.minecraft.clone()),
        })
    }
}

impl ProjectInfo {
    pub fn update_for(&self, entry: &Entry) -> Option<&ReleaseFile> {
        self.newer
            .as_ref()
            .filter(|release| entry.version().number() != Some(release.version_number.as_str()))
    }
}

pub type Projects = HashMap<EntryKey, ProjectInfo>;

struct ProjectLookup<'a> {
    entry: &'a Entry,
    here: Option<&'a PackHeader>,
    project: &'a str,
    loaders: Vec<String>,
    minecraft: Option<String>,
}

fn add_lookups<'a>(
    entries: &'a [Entry],
    above: Option<&'a PackHeader>,
    pack: &PackHeader,
    found: &mut Vec<ProjectLookup<'a>>,
) {
    for entry in entries {
        let here = entry.group_header().map(Arc::as_ref).or(above);
        if let Some(modrinth) = entry.modrinth() {
            let header = here.unwrap_or(pack);
            let loaders = match &modrinth.loader {
                Some(loader) => vec![loader.clone()],
                None => ProjectKind::loaders_for_folder(&entry.folder, &header.loaders),
            };

            found.push(ProjectLookup {
                entry,
                here,
                project: &modrinth.id,
                loaders,
                minecraft: header.minecraft.clone(),
            });
        }
        add_lookups(&entry.children, here, pack, found);
    }
}

pub async fn identify_files(
    ctx: &AppContext,
    sha512: &[String],
) -> Result<HashMap<String, ModrinthAddon>> {
    let mut files = HashMap::new();
    let mut unknown = Vec::new();
    for hash in sha512 {
        let records = ctx.store.packages();
        match records
            .read_record_of_file::<(String, String)>(hash)
            .await
            .into_diagnostic()?
        {
            Some((project, version)) => {
                files.insert(hash.clone(), ModrinthAddon::new(project, Some(version)));
            }
            None => unknown.push(hash.clone()),
        }
    }
    if unknown.is_empty() {
        return Ok(files);
    }

    let found = ctx
        .modrinth()
        .versions_of_files(&unknown, ModrinthHashAlgorithm::Sha512)
        .await
        .into_diagnostic()?;
    files.extend(found.into_iter().map(|(hash, version)| {
        let file = ModrinthAddon::new(version.project_id.to_string(), Some(version.id.0));

        (hash, file)
    }));

    Ok(files)
}

pub async fn look_up(ctx: &AppContext, header: &PackHeader, entries: &[Entry]) -> Result<Projects> {
    let client = ctx.modrinth();
    let mut found = Vec::new();
    add_lookups(entries, None, header, &mut found);

    let ids: Vec<ModrinthProjectId> = found
        .iter()
        .map(|wanted| ModrinthProjectId(wanted.project.to_owned()))
        .collect();
    let projects = ctx
        .modrinth_projects
        .projects(&client, &ids)
        .await
        .into_diagnostic()?;
    let held = held_versions(&client, &found).await?;
    let mut latest = latest_by_hash(&client, &found, &held).await?;
    latest.extend(latest_by_project(ctx, &found, &held).await?);
    let mut floating = latest_matching(ctx, &found, &held).await?;

    Ok(found
        .iter()
        .filter_map(|wanted| {
            let project = project_named(&projects, wanted.project)?;
            let current = current_of(wanted, &held);
            let mut info = describe(project, current, latest.get(&wanted.entry.id));
            match floating.remove(&wanted.entry.id) {
                Some(Some(number)) => info.latest_matching = Some(number),
                Some(None) => info.why_no_version_matches = Some(nothing_matches(wanted.entry)),
                None => {}
            }

            Some((EntryKey::of(wanted.entry, wanted.here)?, info))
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
    wanted: &[ProjectLookup<'_>],
) -> Result<Vec<ModrinthVersion>> {
    let ids: Vec<ModrinthVersionId> = wanted
        .iter()
        .filter_map(|wanted| wanted.entry.modrinth_version_id())
        .map(|id| ModrinthVersionId(id.to_owned()))
        .collect();
    fetch_versions(client, &ids).await.into_diagnostic()
}

fn current_of<'a>(
    wanted: &ProjectLookup,
    held: &'a [ModrinthVersion],
) -> Option<&'a ModrinthVersion> {
    let id = wanted.entry.modrinth_version_id()?;

    held.iter().find(|version| version.id.0 == id)
}

fn describe(
    project: &ModrinthProject,
    current: Option<&ModrinthVersion>,
    latest: Option<&Latest>,
) -> ProjectInfo {
    let newer = latest.and_then(|latest| match current {
        Some(current) => (latest.version.id != current.id
            && latest.version.date_published > current.date_published)
            .then(|| release_of(&latest.version))?,
        None => latest
            .is_newer_than_pin
            .then(|| release_of(&latest.version))?,
    });

    ProjectInfo {
        slug: project.slug.clone(),
        project_id: project.id.to_string(),
        version_number: current.map(|version| version.version_number.clone()),
        latest_matching: None,
        why_no_version_matches: None,
        newer,
        requires: current.into_iter().flat_map(required_by).collect(),
    }
}

struct Latest {
    version: ModrinthVersion,
    is_newer_than_pin: bool,
}

fn least_stable_to_offer(wanted: &ProjectLookup, held: &[ModrinthVersion]) -> ModrinthVersionType {
    match current_of(wanted, held) {
        Some(current) if !wanted.entry.follows_latest() => current.version_type,
        _ => version_type_of(wanted.entry.channel().unwrap_or_default()),
    }
}

fn types_from(least_stable: ModrinthVersionType) -> Vec<ModrinthVersionType> {
    [
        ModrinthVersionType::Release,
        ModrinthVersionType::Beta,
        ModrinthVersionType::Alpha,
    ]
    .into_iter()
    .filter(|version_type| version_type.is_at_least(least_stable))
    .collect()
}

type Filters = (Vec<String>, Option<String>, usize);

async fn latest_by_hash(
    client: &ModrinthClient,
    wanted: &[ProjectLookup<'_>],
    held: &[ModrinthVersion],
) -> Result<HashMap<EntryId, Latest>> {
    let mut groups: BTreeMap<Filters, Vec<(&ProjectLookup, &str)>> = BTreeMap::new();

    for wanted in wanted {
        if let Some(hash) = wanted.entry.sha512() {
            let types = types_from(least_stable_to_offer(wanted, held)).len();
            let filters = (wanted.loaders.clone(), wanted.minecraft.clone(), types);
            let group = groups.entry(filters);
            group.or_default().push((wanted, hash));
        }
    }
    let mut latest = HashMap::new();

    for ((loaders, minecraft, _), files) in groups {
        let request = ModrinthFileUpdates {
            hashes: files.iter().map(|(_, hash)| (*hash).to_owned()).collect(),
            algorithm: ModrinthHashAlgorithm::Sha512,
            loaders,
            game_versions: minecraft.into_iter().collect(),
            version_types: types_from(least_stable_to_offer(files[0].0, held)),
        };
        let found = client
            .latest_versions_of_files(&request)
            .await
            .into_diagnostic()?;

        latest.extend(files.iter().filter_map(|(wanted, hash)| {
            let version = found.get(*hash)?.clone();
            let latest = Latest {
                version,
                is_newer_than_pin: false,
            };

            Some((wanted.entry.id.clone(), latest))
        }));
    }

    Ok(latest)
}

async fn latest_by_project(
    ctx: &AppContext,
    wanted: &[ProjectLookup<'_>],
    held: &[ModrinthVersion],
) -> Result<HashMap<EntryId, Latest>> {
    let unhashed = wanted.iter().filter(|wanted| {
        current_of(wanted, held).is_none() && wanted.entry.is_pinned()
            || wanted.entry.sha512().is_none() && wanted.entry.modrinth_version_id().is_some()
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
    let mut latest = HashMap::new();

    while let Some(answer) = requests.next().await {
        let (wanted, versions) = answer?;
        let version = wanted.entry.version();
        let pin = version.number();
        let channel = wanted.entry.channel().unwrap_or_default();
        let taken = select_version(&versions, VersionRequest::Latest(channel));
        let pinned_at = versions.iter().position(|version| {
            pin.is_some_and(|pin| version.version_number == pin || version.id.0 == pin)
        });

        if let Some(taken) = taken {
            let is_newer_than_pin = pinned_at
                .is_some_and(|pinned| versions[..pinned].iter().any(|newer| newer.id == taken.id));
            latest.insert(
                wanted.entry.id.clone(),
                Latest {
                    version: taken.clone(),
                    is_newer_than_pin,
                },
            );
        }
    }

    Ok(latest)
}

fn nothing_matches(entry: &Entry) -> String {
    let requested = entry.version_request().label().to_owned();

    ProviderError::NoMatchingVersion { requested }.to_string()
}

async fn latest_matching(
    ctx: &AppContext,
    wanted: &[ProjectLookup<'_>],
    held: &[ModrinthVersion],
) -> Result<HashMap<EntryId, Option<String>>> {
    let floating = wanted
        .iter()
        .filter(|wanted| wanted.entry.follows_latest() && current_of(wanted, held).is_none());
    let asked: Vec<_> = floating
        .map(|wanted| async move {
            let minecraft = wanted.minecraft.as_deref();
            let loaders = wanted.loaders.clone();
            let versions = compatible_versions(ctx, wanted.project, loaders, minecraft).await?;
            let taken = select_version(&versions, wanted.entry.version_request());

            let number = taken.map(|version| version.version_number.clone());

            Ok::<_, miette::Report>((wanted, number))
        })
        .collect();
    let mut requests = stream::iter(asked).buffer_unordered(CONCURRENCY);
    let mut numbers = HashMap::new();

    while let Some(answer) = requests.next().await {
        let (wanted, number) = answer?;
        numbers.insert(wanted.entry.id.clone(), number);
    }

    Ok(numbers)
}
