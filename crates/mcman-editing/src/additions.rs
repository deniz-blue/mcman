use std::{collections::HashSet, path::Path};

use mcman_api::modrinth::{
    ModrinthClient, ModrinthDependencyType, ModrinthProject, ModrinthProjectId, ModrinthVersion,
    ModrinthVersionType,
};
use mcman_edit::{NewAddon, PackHeader, PinnedDownload, ProviderListing};
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    location::Location,
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{channel::Channel, modrinth::ModrinthAddon, Addon, AddonSource},
    package::source::PinnedInput,
};
use mcman_output::TaskHandle;
use mcman_types::Side;
use miette::{bail, miette, IntoDiagnostic, Result};

use crate::{candidate::Candidate, releases::compatible_versions};
use mcman_model::project_kind::ProjectKind;
use mcman_resolve::{
    addon::{ResolveAddon, ResolveContext},
    context::AppContext,
    fetched_this_run::FetchedThisRun,
    modrinth_projects::fetch_projects,
    package_cache::download::download_into_store,
};

pub type PlannedAddons = Vec<Result<NewAddon, String>>;

pub async fn plan_resolved(
    ctx: &AppContext,
    header: &PackHeader,
    kind: ProjectKind,
    candidate: &Candidate,
    manifest: &Path,
) -> Result<NewAddon> {
    let source = candidate.source.clone();
    let folder = RelativePath::parse(candidate.install_folder(kind)).into_diagnostic()?;
    let context = ResolveContext {
        app: ctx,
        manifest: &Location::Path(manifest.to_owned()),
        platforms: &header.platforms,
        folder: &folder,
        this_run: &FetchedThisRun::default(),
        parent: &TaskHandle::silent(),
    };
    let resolved = source.resolve(&context).await.into_diagnostic()?;
    let download = resolved
        .packages
        .iter()
        .flat_map(|package| &package.inputs)
        .find_map(|input| match input {
            PinnedInput::Download(download) => Some(download),
            _ => None,
        });
    let version = resolved
        .version_number
        .clone()
        .or_else(|| version_of(&resolved.resolved));
    let listing = match (candidate.curseforge_project_id, &resolved.resolved) {
        (Some(project), AddonSource::CurseForge(file)) => ProviderListing::CurseForge {
            project,
            file: file
                .version
                .as_deref()
                .and_then(|id| id.parse().ok())
                .ok_or_else(|| miette!("CurseForge named no file"))?,
        },
        _ => ProviderListing::Url,
    };

    Ok(NewAddon {
        name: candidate.entry_name(),
        title: candidate.title(),
        source,
        side: candidate.side(),
        folder: candidate.install_folder(kind),
        version,
        download: download.map(|download| PinnedDownload {
            file_name: download.path.to_string(),
            url: download.url.clone(),
            checksums: download.checksums.clone(),
            size: download.size,
            listing,
        }),
    })
}

pub async fn complete_downloads(
    ctx: &AppContext,
    planned: &mut PlannedAddons,
    listed: &[ChecksumAlgorithm],
) -> Result<()> {
    if listed.is_empty() {
        return Ok(());
    }
    let downloads = planned.iter_mut().flatten();
    for download in downloads.filter_map(|addon| addon.download.as_mut()) {
        let has_every_one = listed
            .iter()
            .all(|algorithm| download.checksums.get(*algorithm).is_some());
        if has_every_one && download.size.is_some() {
            continue;
        }
        let (_, stored) = download_into_store(
            ctx,
            &download.url,
            download.size,
            Some(&download.checksums),
            TaskHandle::silent(),
        )
        .await?;
        let found = ctx
            .store
            .objects()
            .checksum(&stored.key, ChecksumAlgorithm::ALL)
            .await?;
        download.checksums = download.checksums.clone().merge(found);
        download.size = Some(stored.size);
    }

    Ok(())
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

pub async fn plan_modrinth(
    ctx: &AppContext,
    header: &PackHeader,
    kind: ProjectKind,
    addon: &ModrinthAddon,
    present: &[Addon],
) -> Result<PlannedAddons> {
    let client = ctx.modrinth();
    let wanted = project_of(ctx, &client, &addon.id).await?;
    let side = wanted.side().unwrap_or_default();
    let mut present = present_ids(&client, present, side).await?;
    if present.contains(wanted.id.as_str()) {
        bail!("it is already there");
    }
    let mut waiting = vec![addon.id.clone()];
    let mut planned = Vec::new();
    let mut asked = 0;

    while let Some(id) = waiting.get(asked).cloned() {
        asked += 1;
        let project = project_of(ctx, &client, &id).await?;
        let kind = match (asked, kind) {
            (1, _) | (_, ProjectKind::Plugin) => kind,
            _ => ProjectKind::Mod,
        };
        let versions = compatible_versions(
            ctx,
            project.id.as_str(),
            kind.loaders(&header.loaders),
            header.minecraft.as_deref(),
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

async fn present_ids(
    client: &ModrinthClient,
    present: &[Addon],
    side: Side,
) -> Result<HashSet<String>> {
    let ids: Vec<ModrinthProjectId> = present
        .iter()
        .filter(|there| {
            let one_side = there.meta.side.and_then(Side::narrowed);

            one_side.is_none_or(|it| it == side)
        })
        .filter_map(|there| match &there.source {
            AddonSource::Modrinth(there) => Some(ModrinthProjectId(there.id.clone())),
            _ => None,
        })
        .collect();
    let projects = fetch_projects(client, &ids).await.into_diagnostic()?;
    let found = projects.into_iter().map(|project| project.id);

    Ok(found.chain(ids).map(|id| id.0).collect())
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
) -> Option<NewAddon> {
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

    Some(NewAddon {
        name: project.slug.clone(),
        title: project.title.clone(),
        source: AddonSource::Modrinth(ModrinthAddon {
            id: project.slug.clone(),
            version: picked.map(str::to_owned),
            channel: channel.filter(|_| picked.is_none()),
            loader: kind.declared_loader().map(str::to_owned),
            files: Vec::new(),
        }),
        side: project.side(),
        folder: kind.folder(),
        version: Some(version.version_number.clone()),
        download: Some(PinnedDownload {
            file_name: file.filename.clone(),
            url: file.url.clone(),
            checksums,
            size: Some(file.size),
            listing: ProviderListing::Modrinth {
                project: project.id.to_string(),
                version: version.id.0.clone(),
            },
        }),
    })
}
