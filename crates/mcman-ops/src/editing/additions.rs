use std::{collections::HashSet, path::PathBuf};

use mcman_api::modrinth::{
    ModrinthClient, ModrinthDependencyType, ModrinthProject, ModrinthProjectId,
    ModrinthSideSupport, ModrinthVersion, ModrinthVersionType,
};
use mcman_edit::{Listing, NewAddon, PackHeader, PinnedDownload};
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    location::Location,
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{channel::Channel, modrinth::ModrinthAddon, AddonSource},
    package::source::PinnedInput,
};
use mcman_output::TaskHandle;
use mcman_types::Side;
use miette::{bail, miette, IntoDiagnostic, Result};

use crate::{
    context::AppContext,
    editing::{releases::compatible_versions, Candidate, ProjectKind},
    package_cache::download::download_into_store,
    resolve::{
        addon::{ResolveAddon, ResolveContext},
        fetch_projects, FetchedThisRun,
    },
};

#[derive(Clone, Debug, Default)]
pub struct Present {
    pub client: Vec<String>,
    pub server: Vec<String>,
    pub both: Vec<String>,
}

impl Present {
    fn on(&self, side: Side) -> &[String] {
        match side {
            Side::Client => &self.client,
            Side::Server => &self.server,
            Side::Both => &self.both,
        }
    }
}

#[derive(Clone, Debug)]
pub struct AdditionRequest {
    pub header: PackHeader,
    pub kind: ProjectKind,
    pub candidate: Candidate,
    pub present: Present,
    pub manifest: PathBuf,
    pub listed_checksums: &'static [ChecksumAlgorithm],
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Addition {
    pub addons: Vec<NewAddon>,
    pub unavailable: Vec<String>,
}

pub async fn plan_addition(ctx: &AppContext, request: &AdditionRequest) -> Result<Addition> {
    let mut addition = match &request.candidate {
        Candidate::Modrinth {
            project, version, ..
        } => plan_modrinth(ctx, request, project, version.as_deref()).await?,
        _ => Addition {
            addons: vec![resolved_once(ctx, request).await?],
            unavailable: Vec::new(),
        },
    };
    if !request.listed_checksums.is_empty() {
        for addon in &mut addition.addons {
            if let Some(download) = &mut addon.download {
                complete(ctx, download, request.listed_checksums).await?;
            }
        }
    }

    Ok(addition)
}

async fn complete(
    ctx: &AppContext,
    download: &mut PinnedDownload,
    listed: &[ChecksumAlgorithm],
) -> Result<()> {
    let has_every_one = listed
        .iter()
        .all(|algorithm| download.checksums.get(*algorithm).is_some());
    if has_every_one && download.size.is_some() {
        return Ok(());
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

    Ok(())
}

async fn resolved_once(ctx: &AppContext, request: &AdditionRequest) -> Result<NewAddon> {
    let candidate = &request.candidate;
    let source = candidate.addon_source()?;
    let folder = RelativePath::parse(candidate.install_folder(request.kind)).into_diagnostic()?;
    let context = ResolveContext {
        app: ctx,
        manifest: &Location::Path(request.manifest.clone()),
        platforms: &request.header.platforms,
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
    let listing = match (candidate, &resolved.resolved) {
        (Candidate::CurseForge { project_id, .. }, AddonSource::CurseForge(file)) => {
            Listing::CurseForge {
                project: *project_id,
                file: file
                    .version
                    .as_deref()
                    .and_then(|id| id.parse().ok())
                    .ok_or_else(|| miette!("CurseForge named no file"))?,
            }
        }
        _ => Listing::Url,
    };

    Ok(NewAddon {
        name: candidate.entry_name(),
        title: candidate.title(),
        source,
        side: candidate.side(),
        folder: candidate.install_folder(request.kind),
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
    request: &AdditionRequest,
    project: &str,
    wanted_version: Option<&str>,
) -> Result<Addition> {
    let (header, kind, present) = (&request.header, request.kind, &request.present);
    let client = ctx.modrinth();
    let wanted = project_of(ctx, &client, project).await?;
    let side = side_of(wanted.client_side, wanted.server_side).unwrap_or_default();
    let mut present = present_ids(&client, present.on(side)).await?;
    if present.contains(project) {
        bail!("it is already there");
    }
    let mut waiting = vec![project.to_owned()];
    let mut addition = Addition::default();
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

        let picked = wanted_version.filter(|_| asked == 1);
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
            addition.unavailable.push(project.title.clone());
            continue;
        };

        for dependency in required_by(version) {
            if present.insert(dependency.clone()) {
                waiting.push(dependency);
            }
        }
        present.insert(project.id.to_string());
        addition
            .addons
            .extend(new_addon(&project, version, kind, picked));
    }

    Ok(addition)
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

fn side_of(client: ModrinthSideSupport, server: ModrinthSideSupport) -> Option<Side> {
    let unsupported = ModrinthSideSupport::Unsupported;
    let supported = |support| {
        matches!(
            support,
            ModrinthSideSupport::Required | ModrinthSideSupport::Optional
        )
    };

    match (client, server) {
        (client, server) if server == unsupported && client != unsupported => Some(Side::Client),
        (client, server) if client == unsupported && server != unsupported => Some(Side::Server),
        (client, server) if supported(client) && supported(server) => Some(Side::Both),
        _ => None,
    }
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
        side: side_of(project.client_side, project.server_side),
        folder: kind.folder(),
        version: Some(version.version_number.clone()),
        download: Some(PinnedDownload {
            file_name: file.filename.clone(),
            url: file.url.clone(),
            checksums,
            size: Some(file.size),
            listing: Listing::Modrinth {
                project: project.id.to_string(),
                version: version.id.0.clone(),
            },
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_side_modrinth_does_not_state_is_no_side() {
        use ModrinthSideSupport::{Optional, Required, Unknown, Unsupported};

        assert_eq!(side_of(Required, Unsupported), Some(Side::Client));
        assert_eq!(side_of(Unsupported, Optional), Some(Side::Server));
        assert_eq!(side_of(Required, Optional), Some(Side::Both));
        assert_eq!(side_of(Unknown, Unknown), None);
        assert_eq!(side_of(Required, Unknown), None);
    }
}
