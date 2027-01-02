use std::{collections::HashSet, path::Path};

use mcman_api::modrinth::{
    ModrinthClient, ModrinthDependencyType, ModrinthProject, ModrinthProjectId, ModrinthVersion,
    ModrinthVersionType,
};
use mcman_edit::{entry_name, Addition, Entry, InsertionPoint, PackDocument, PackHeader};
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    location::Location,
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{channel::Channel, modrinth::ModrinthAddon, Addon, AddonMeta, AddonSource},
    lockfile::File,
};
use mcman_output::TaskHandle;
use mcman_types::Side;
use miette::{bail, miette, IntoDiagnostic, Result};

use crate::providers::modrinth::compatible_versions;
use mcman_model::project_kind::ProjectKind;
use mcman_resolve::{
    addon::{spigot::find_resource, ResolveAddon, ResolveContext},
    context::AppContext,
    fetched_this_run::FetchedThisRun,
    identified::{AddonDownload, IdentifiedFile, IdentifiedFiles},
    modrinth_projects::{fetch_projects, kind_without_a_mod_loader},
    package_cache::download::download_into_store,
};

pub type PlannedAddons = Vec<Result<PlannedAddon, String>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannedAddon {
    pub addition: Addition,
    pub kind: ProjectKind,
}

impl PlannedAddon {
    pub fn install_folder(&self) -> &'static str {
        self.kind.install_folder(self.addition.addon.source.kind())
    }
}

pub async fn plan_addition(
    ctx: &AppContext,
    document: &dyn PackDocument,
    addon: &AddonSource,
    place: &InsertionPoint,
    kind: ProjectKind,
) -> Result<PlannedAddons> {
    let header = header_at(document, place);
    let mut planned = if let AddonSource::Modrinth(addon) = addon {
        let present = |side| {
            document.manifest().map_or_else(
                || Entry::modrinth_projects(&document.entries(), side),
                |manifest| manifest.projects_present(place, side),
            )
        };

        plan_modrinth(ctx, &header, kind, addon, present).await?
    } else {
        let manifest = document
            .manifest()
            .map_or(Path::new(""), |manifest| &manifest.path);

        vec![Ok(resolved_once(ctx, &header, kind, addon, manifest).await?)]
    };
    let listed = document.listed_checksums();
    if !listed.is_empty() {
        for planned in planned.iter_mut().flatten() {
            if let Some(file) = &mut planned.addition.file {
                complete(ctx, file, listed).await?;
            }
        }
    }

    Ok(planned)
}

fn header_at(document: &dyn PackDocument, place: &InsertionPoint) -> PackHeader {
    let anchor = match place {
        InsertionPoint::Into(id) | InsertionPoint::Before(id) | InsertionPoint::After(id) => {
            Some(id)
        }
        InsertionPoint::InFolder(_) => None,
    };

    let entries = document.entries();

    anchor
        .and_then(|id| Entry::find(&entries, id)?.group_header.clone())
        .map_or_else(|| document.header(), |header| header.as_ref().clone())
}

async fn complete(ctx: &AppContext, file: &mut File, listed: &[ChecksumAlgorithm]) -> Result<()> {
    let Some(download) = file.download() else {
        return Ok(());
    };
    let has_every_one = listed
        .iter()
        .all(|algorithm| download.checksum(*algorithm).is_some());
    if has_every_one && download.size.is_some() {
        return Ok(());
    }
    let (_, stored) = download_into_store(
        ctx,
        &download.url,
        download.size,
        download.checksums.as_ref(),
        TaskHandle::silent(),
    )
    .await?;
    let found = ctx
        .store
        .objects()
        .checksum(&stored.key, ChecksumAlgorithm::ALL)
        .await?;
    file.checksums = Some(match download.checksums {
        Some(listed) => listed.merge(found),
        None => found,
    });
    file.size = Some(stored.size);

    Ok(())
}

async fn resolved_once(
    ctx: &AppContext,
    header: &PackHeader,
    kind: ProjectKind,
    addon: &AddonSource,
    manifest: &Path,
) -> Result<PlannedAddon> {
    let context = ResolveContext {
        app: ctx,
        manifest: &Location::Path(manifest.to_owned()),
        platforms: &header.platforms,
        this_run: &FetchedThisRun::default(),
        parent: &TaskHandle::silent(),
    };
    let resolved = addon.resolve(&context).await.into_diagnostic()?;
    let exact = resolved.entry.addon.as_ref().unwrap_or(addon);
    let outputs = resolved.entry.downloads();
    let download = outputs.chain(resolved.entry.input_downloads()).next();
    let version = resolved
        .version_number
        .clone()
        .or_else(|| version_of(exact));
    let identified = match &download {
        Some(download) => {
            let listed = AddonDownload {
                addon: exact,
                download: download.clone(),
            };

            IdentifiedFiles::find(ctx, &[listed])
                .await?
                .of(download)
                .cloned()
        }
        None => None,
    };
    let title = match addon {
        AddonSource::Spigot(spigot) => {
            let found = find_resource(&ctx.spiget(), &spigot.resource).await;

            found.into_diagnostic()?.name
        }
        _ => match &identified {
            Some(found @ IdentifiedFile::CurseForge { .. }) => {
                found.title().map_or_else(|| title_of(addon), str::to_owned)
            }
            Some(IdentifiedFile::Modrinth { .. }) | None => title_of(addon),
        },
    };

    let file = download.as_ref().map(|download| File {
        addon: identified.as_ref().map(IdentifiedFile::exact_addon),
        ..File::from(download)
    });

    Ok(PlannedAddon {
        addition: Addition {
            addon: Addon {
                source: addon.clone(),
                meta: meta_of(title, addon.kind().runs_only_on()),
            },
            file,
            version_number: version,
        },
        kind,
    })
}

fn meta_of(name: String, side: Option<Side>) -> AddonMeta {
    AddonMeta {
        side,
        name: Some(name),
        ..AddonMeta::default()
    }
}

pub fn title_of(addon: &AddonSource) -> String {
    match addon {
        AddonSource::GitHub(github) => github.repository.name().to_owned(),
        AddonSource::Maven(maven) => maven.artifact.clone(),
        AddonSource::Fabric(_) | AddonSource::NeoForge(_) | AddonSource::Forge(_) => {
            format!("{} {}", addon.kind().source_name(), addon.name())
        }
        _ => entry_name(addon),
    }
}

pub(super) fn version_of(resolved: &AddonSource) -> Option<String> {
    match resolved {
        AddonSource::Modrinth(addon) => addon.version.clone(),
        AddonSource::Hangar(addon) => addon.version.clone(),
        AddonSource::GitHub(addon) => addon.tag.clone(),
        AddonSource::Maven(addon) => addon.version.clone(),
        AddonSource::Fabric(addon) => addon.loader.clone(),
        AddonSource::NeoForge(addon) => addon.version.clone(),
        AddonSource::Forge(addon) => addon.version.clone(),
        AddonSource::PaperMc(addon) => match (&addon.version, &addon.build) {
            (Some(version), Some(build)) => Some(format!("{version} #{build}")),
            _ => None,
        },
        _ => None,
    }
}

async fn plan_modrinth(
    ctx: &AppContext,
    header: &PackHeader,
    kind: ProjectKind,
    addon: &ModrinthAddon,
    present: impl Fn(Side) -> Vec<String>,
) -> Result<PlannedAddons> {
    let client = ctx.modrinth();
    let wanted = project_of(ctx, &client, &addon.id).await?;
    let side = wanted.side().unwrap_or_default();
    let mut present = present_ids(&client, &present(side)).await?;
    if present.contains(wanted.id.as_str()) {
        bail!("it is already there");
    }
    let mut waiting = vec![addon.id.clone()];
    let mut planned = Vec::new();
    let mut asked = 0;

    while let Some(id) = waiting.get(asked).cloned() {
        asked += 1;
        let project = project_of(ctx, &client, &id).await?;
        let kind = kind_without_a_mod_loader(&project).unwrap_or(match (asked, kind) {
            (1, _) | (_, ProjectKind::Plugin) => kind,
            _ => ProjectKind::Mod,
        });
        let versions = compatible_versions(
            ctx,
            project.id.as_str(),
            None,
            kind.loaders(&header.loaders),
            header.minecraft(),
        )
        .await?;

        let picked = addon.version.as_deref().filter(|_| asked == 1);
        let version = match picked {
            Some(picked) => versions
                .iter()
                .find(|version| version.version_number == picked || version.id.0 == picked),
            None => preferred(&versions),
        };

        let Some(version) = version else {
            if asked == 1 {
                let named = picked
                    .map(|picked| format!(" {picked}"))
                    .unwrap_or_default();
                bail!("{} has no version{named} for this pack", project.title);
            }
            planned.push(Err(project.title.clone()));
            continue;
        };

        for dependency in required_by(version) {
            if present.insert(dependency.clone()) {
                waiting.push(dependency);
            }
        }
        present.insert(project.id.to_string());
        planned.extend(new_addon(&project, version, kind, picked).map(Ok));
    }

    Ok(planned)
}

async fn present_ids(client: &ModrinthClient, present: &[String]) -> Result<HashSet<String>> {
    let ids: Vec<ModrinthProjectId> = present.iter().cloned().map(ModrinthProjectId).collect();
    let projects = fetch_projects(client, &ids).await.into_diagnostic()?;

    Ok(projects
        .into_iter()
        .map(|project| project.id.0)
        .chain(present.iter().cloned())
        .collect())
}

async fn project_of(
    ctx: &AppContext,
    client: &ModrinthClient,
    id: &str,
) -> Result<ModrinthProject> {
    let id = ModrinthProjectId(id.to_owned());
    let found = ctx
        .modrinth_projects
        .project(client, &id)
        .await
        .into_diagnostic()?;

    match found {
        Some(project) => Ok(project),
        None => Err(miette!("Modrinth has no project `{id}`")),
    }
}

fn preferred(versions: &[ModrinthVersion]) -> Option<&ModrinthVersion> {
    versions
        .iter()
        .find(|version| version.version_type == ModrinthVersionType::Release)
        .or_else(|| versions.first())
}

pub(super) fn required_by(version: &ModrinthVersion) -> impl Iterator<Item = String> + '_ {
    version
        .dependencies
        .iter()
        .filter(|dependency| dependency.dependency_type == ModrinthDependencyType::Required)
        .filter_map(|dependency| Some(dependency.project_id.as_ref()?.0.clone()))
}

fn new_addon(
    project: &ModrinthProject,
    version: &ModrinthVersion,
    kind: ProjectKind,
    picked: Option<&str>,
) -> Option<PlannedAddon> {
    let file = version.primary_file()?;
    let channel = match version.version_type {
        ModrinthVersionType::Release => None,
        ModrinthVersionType::Beta => Some(Channel::Beta),
        ModrinthVersionType::Alpha | ModrinthVersionType::Unknown => Some(Channel::Alpha),
    };
    let mut checksums =
        Checksums::new(ChecksumAlgorithm::Sha512, file.hashes.sha512.clone()).ok()?;
    if let Ok(sha1) = Checksums::new(ChecksumAlgorithm::Sha1, file.hashes.sha1.clone()) {
        checksums = checksums.merge(sha1);
    }

    let source = AddonSource::Modrinth(ModrinthAddon {
        channel: channel.filter(|_| picked.is_none()),
        loader: kind
            .declared_loader()
            .filter(|_| kind_without_a_mod_loader(project).is_none())
            .map(str::to_owned),
        ..ModrinthAddon::new(&project.slug, picked.map(str::to_owned))
    });
    let listed = ModrinthAddon::new(project.id.to_string(), Some(version.id.0.clone()));
    let file = File {
        url: Some(file.url.clone()),
        checksums: Some(checksums),
        size: Some(file.size),
        addon: Some(AddonSource::Modrinth(listed)),
        ..File::at(RelativePath::parse(&file.filename).ok()?)
    };

    Some(PlannedAddon {
        addition: Addition {
            addon: Addon {
                source,
                meta: meta_of(project.title.clone(), project.side()),
            },
            file: Some(file),
            version_number: Some(version.version_number.clone()),
        },
        kind,
    })
}
