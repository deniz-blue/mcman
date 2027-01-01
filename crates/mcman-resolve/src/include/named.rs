use mcman_api::{
    curseforge::CurseForgeClass,
    modrinth::{ModrinthProjectId, ModrinthProjectType},
};
use mcman_io::{checksum::Checksums, location::Location};
use mcman_model::{
    addons::{curseforge::CurseForgeAddon, download::DownloadAddon, file::FileAddon, AddonSource},
    manifest::{EntryNodeKind, Include},
};

use crate::{
    addon::{curseforge::find_project, ResolveAddon, ResolveContext},
    context::AppContext,
    error::ProviderError,
    git::GitError,
    include::{on_disk::pack_on_disk, pack_file_name},
    locking::LockKey,
};

pub(super) struct NamedPack {
    pub(super) location: Location,
    pub(super) checksums: Option<Checksums>,
    pub(super) size: Option<u64>,
    pub(super) key: String,
    pub(super) addon: Option<AddonSource>,
}

impl NamedPack {
    pub(super) async fn of(
        context: &ResolveContext<'_>,
        include: &Include,
    ) -> Result<Self, ProviderError> {
        let source = &include.source;

        match source {
            AddonSource::File(file) => Self::at(Location::Path(file.from.clone())),
            AddonSource::Download(download) => Ok(Self {
                checksums: download.checksums.clone(),
                size: download.size,
                ..Self::at(Location::from(download.url.clone()))?
            }),
            AddonSource::Folder(_) => Self::on_disk(context, include, source.clone()).await,
            AddonSource::Git(_) => {
                let resolved = source.resolve(context).await;
                let entry = resolved.map_err(nothing_to_include)?.entry;
                let exact = entry.addon.unwrap_or_else(|| source.clone());

                Self::on_disk(context, include, exact).await
            }
            AddonSource::Modrinth(_)
            | AddonSource::CurseForge(_)
            | AddonSource::GitHub(_)
            | AddonSource::Maven(_)
            | AddonSource::Jenkins(_)
            | AddonSource::Hangar(_)
            | AddonSource::Spigot(_)
            | AddonSource::PaperMc(_)
            | AddonSource::Fabric(_)
            | AddonSource::NeoForge(_)
            | AddonSource::Forge(_)
            | AddonSource::BuildTools(_) => Self::hosted(context, source).await,
        }
    }

    fn at(location: Location) -> Result<Self, ProviderError> {
        let path = pack_file_name(&location)?;
        let written = match &location {
            Location::Url(url) => AddonSource::Download(DownloadAddon {
                url: url.to_string(),
                path,
                checksums: None,
                size: None,
            }),
            Location::Path(from) => AddonSource::File(FileAddon {
                from: from.clone(),
                path,
            }),
        };

        Ok(Self {
            location,
            checksums: None,
            size: None,
            key: written.line(),
            addon: None,
        })
    }

    async fn on_disk(
        context: &ResolveContext<'_>,
        include: &Include,
        exact: AddonSource,
    ) -> Result<Self, ProviderError> {
        let source = &include.source;
        let location = pack_on_disk(context.app, context.manifest, include, &exact)
            .await?
            .ok_or_else(|| ProviderError::NoPackFile {
                used: include.label(),
            })?;

        Ok(Self {
            location,
            checksums: None,
            size: None,
            key: source.lock_key(context.platforms),
            addon: Some(exact).filter(|exact| exact.line() != source.line()),
        })
    }

    async fn hosted(
        context: &ResolveContext<'_>,
        source: &AddonSource,
    ) -> Result<Self, ProviderError> {
        let wanted = modpack_of(context.app, source).await?;

        let entry = wanted.resolve(context).await?.entry;
        let used = EntryNodeKind::Include.label(source);
        let downloads: Vec<_> = entry.downloads().collect();
        let download = match downloads.as_slice() {
            [download] => download,
            [] => return Err(ProviderError::NoPackFile { used }),
            _ => return Err(ProviderError::SeveralPackFiles { used }),
        };

        Ok(Self {
            location: Location::from(download.url.clone()),
            checksums: download.checksums.clone(),
            size: None,
            key: source.lock_key(context.platforms),
            addon: entry.addon.filter(|exact| exact.line() != source.line()),
        })
    }
}

fn nothing_to_include(error: ProviderError) -> ProviderError {
    match error {
        ProviderError::Git(GitError::NothingAt { url, path, .. }) => {
            ProviderError::NothingToIncludeAt { path, folder: url }
        }
        error => error,
    }
}

async fn modpack_of(ctx: &AppContext, source: &AddonSource) -> Result<AddonSource, ProviderError> {
    let (name, is_a_modpack, found) = match source {
        AddonSource::Modrinth(addon) => {
            let project = ctx
                .modrinth_projects
                .project(&ctx.modrinth(), &ModrinthProjectId(addon.id.clone()))
                .await?
                .ok_or_else(|| ProviderError::NotFound {
                    kind: "Modrinth project",
                    name: addon.id.clone(),
                })?;

            (
                &addon.id,
                project.project_type == Some(ModrinthProjectType::Modpack),
                source.clone(),
            )
        }
        AddonSource::CurseForge(addon) => {
            let client = ctx
                .curseforge()
                .ok_or_else(|| ProviderError::NoCurseForgeKey {
                    name: addon.project.clone(),
                })?;
            let section = CurseForgeClass::Modpacks;
            let project = find_project(&client, &addon.project, section).await?;
            let numbered = CurseForgeAddon {
                project: project.id.to_string(),
                ..addon.clone()
            };

            (
                &addon.project,
                project.class_id == Some(section),
                AddonSource::CurseForge(numbered),
            )
        }
        _ => return Ok(source.clone()),
    };

    if is_a_modpack {
        Ok(found)
    } else {
        Err(ProviderError::NotAModpack { name: name.clone() })
    }
}
