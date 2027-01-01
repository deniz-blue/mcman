use mcman_api::{
    curseforge::CurseForgeClass,
    modrinth::{ModrinthProjectId, ModrinthProjectType},
};
use mcman_io::{checksum::Checksums, location::Location};
use mcman_model::{
    addons::{curseforge::CurseForgeAddon, AddonSource},
    manifest::EntryNodeKind,
};

use crate::{
    addon::{curseforge::find_project, ResolveAddon, ResolveContext},
    context::AppContext,
    error::ProviderError,
    include::NamedPack,
    locking::LockKey,
};

impl NamedPack {
    pub(super) async fn used(
        context: &ResolveContext<'_>,
        source: &AddonSource,
        written: Option<Checksums>,
    ) -> Result<Self, ProviderError> {
        if let AddonSource::File(file) = source {
            return Self::at(Location::Path(file.from.clone()), written);
        }
        let wanted = modpack_of(context.app, source).await?;

        let entry = wanted.resolve(context).await?.entry;
        let used = EntryNodeKind::Use.label(source);
        let downloads: Vec<_> = entry.downloads().collect();
        let download = match downloads.as_slice() {
            [download] => download,
            [] => return Err(ProviderError::NoPackFile { used }),
            _ => return Err(ProviderError::SeveralPackFiles { used }),
        };

        Ok(Self {
            location: Location::from(download.url.clone()),
            checksums: written.or_else(|| download.checksums.clone()),
            key: source.lock_key(context.platforms),
            addon: entry.addon.filter(|exact| exact.line() != source.line()),
        })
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
