use std::path::{Path, PathBuf};

use mcman_io::{
    fs::{files_under, metadata, slashed_name, FsError, GIT_DIRECTORY},
    location::Location,
    relative_path::RelativePath,
};
use mcman_model::{addons::AddonSource, manifest::Include};
use mcman_modpack::{packweave::MODPACK_JSON, packwiz::PACK_TOML};

use crate::{context::AppContext, error::ProviderError, local_sources::read_by_including};

const PACK_FILES: [&str; 2] = [PACK_TOML, MODPACK_JSON];
const PROJECT_FILE: &str = "mcman.kdl";

pub(crate) async fn pack_on_disk(
    ctx: &AppContext,
    manifest: &Location,
    include: &Include,
    exact: &AddonSource,
) -> Result<Option<Location>, ProviderError> {
    match exact {
        AddonSource::File(file) => Ok(Some(Location::Path(file.from.clone()))),
        AddonSource::Folder(folder) => {
            let written = folder.from.display().to_string();
            let Location::Path(root) = manifest.join(&written)? else {
                return Err(ProviderError::LocalFileOfRemoteManifest);
            };
            metadata(&root).await?;
            let pack = pack_in(&root, &include.path_in_folder, &written)?;

            Ok(Some(Location::Path(folder.from.join(pack))))
        }
        AddonSource::Git(git) => {
            let Some(commit) = &git.rev else {
                return Ok(None);
            };
            let clones = &ctx.git_clones;
            let clone = clones.of(&ctx.store, &git.url, commit).await?;
            let taken = read_by_including(git.path.as_path());
            let root = clone.checked_out(taken).await?;
            let found = root.join(pack_in(root, &git.path, &git.url)?);
            let found =
                std::path::absolute(&found).map_err(FsError::wrap("could not read", &found))?;

            Ok(Some(Location::Path(found)))
        }
        AddonSource::Download(_)
        | AddonSource::Modrinth(_)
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
        | AddonSource::BuildTools(_) => Ok(None),
    }
}

fn pack_in(root: &Path, path: &RelativePath, named: &str) -> Result<PathBuf, ProviderError> {
    let chosen = root.join(path);
    if chosen.is_file() {
        return Ok(path.as_path().to_owned());
    }
    if !chosen.is_dir() {
        return Err(ProviderError::NothingToIncludeAt {
            path: path.to_string(),
            folder: named.to_owned(),
        });
    }

    let place = if path.is_root() {
        format!("`{named}`")
    } else {
        format!("`{path}` in `{named}`")
    };
    let here: Vec<&str> = PACK_FILES
        .into_iter()
        .filter(|name| chosen.join(name).is_file())
        .collect();

    match here.as_slice() {
        [name] => Ok(path.as_path().join(name)),
        [] => Err(no_pack(root, &chosen, place)?),
        _ => Err(ProviderError::TwoPackFiles { place }),
    }
}

fn no_pack(root: &Path, chosen: &Path, place: String) -> Result<ProviderError, ProviderError> {
    let found: Vec<String> = files_under(chosen, &[GIT_DIRECTORY])?
        .iter()
        .filter(|file| PACK_FILES.iter().any(|name| file.ends_with(name)))
        .map(|file| format!("path=\"{}\"", slashed_name(root, file)))
        .collect();

    if found.is_empty() && chosen.join(PROJECT_FILE).is_file() {
        return Ok(ProviderError::UnsupportedProject { place });
    }
    let found = (!found.is_empty()).then(|| format!("packs found, write {}", found.join(" or ")));

    Ok(ProviderError::NoPackIn { place, found })
}
