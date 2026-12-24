use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

use mcman_io::relative_path::RelativePath;
use mcman_store::ObjectKey;
use miette::Result;

use crate::{
    context::AppContext,
    install::PathContent,
    package_cache::ObjectFile,
    pull::{cache::ChangeCache, folder::addon_folder},
};

pub(crate) struct RenamedFile {
    pub deleted: RelativePath,
    pub in_next_build: RelativePath,
}

struct Identity {
    mod_ids: Vec<String>,
    modrinth_project: Option<String>,
}

impl Identity {
    fn is_the_same_addon_as(&self, other: &Identity) -> bool {
        let is_one_project =
            self.modrinth_project.is_some() && self.modrinth_project == other.modrinth_project;

        is_one_project || self.mod_ids.iter().any(|id| other.mod_ids.contains(id))
    }
}

/// Addons that `folder` no longer has and that the next build would bring back under another name.
pub(crate) async fn deleted_files_the_pack_renamed<'a>(
    ctx: &AppContext,
    cache: &ChangeCache,
    folder: &Path,
    recorded: &[ObjectFile],
    next_build: impl IntoIterator<Item = (&'a RelativePath, &'a ObjectKey)>,
) -> Result<Vec<RenamedFile>> {
    let next_build: HashMap<&RelativePath, &ObjectKey> = next_build.into_iter().collect();
    let recorded_paths: HashSet<&RelativePath> = recorded.iter().map(|file| &file.path).collect();

    let mut deleted = Vec::new();
    for file in recorded {
        let is_renamed_or_dropped = !next_build.contains_key(&file.path);
        if is_renamed_or_dropped && is_a_missing_addon(cache, folder, &file.path).await? {
            deleted.push((&file.path, &file.object.key));
        }
    }
    if deleted.is_empty() {
        return Ok(Vec::new());
    }
    let mut arriving = Vec::new();
    for (path, key) in &next_build {
        if !recorded_paths.contains(path) && is_a_missing_addon(cache, folder, path).await? {
            arriving.push((*path, *key));
        }
    }
    if arriving.is_empty() {
        return Ok(Vec::new());
    }
    arriving.sort_by(|first, second| first.0.cmp(second.0));

    let both: Vec<(&RelativePath, &ObjectKey)> = deleted.iter().chain(&arriving).copied().collect();
    let identities = identities(ctx, cache, &both).await?;
    let renamed = deleted.iter().filter_map(|(path, key)| {
        let identity = identities.get(key)?;
        let (in_next_build, _) = arriving.iter().find(|(other, other_key)| {
            addon_folder(other) == addon_folder(path)
                && identities
                    .get(other_key)
                    .is_some_and(|other| identity.is_the_same_addon_as(other))
        })?;

        Some(RenamedFile {
            deleted: (*path).clone(),
            in_next_build: (*in_next_build).clone(),
        })
    });

    Ok(renamed.collect())
}

async fn is_a_missing_addon(
    cache: &ChangeCache,
    folder: &Path,
    path: &RelativePath,
) -> Result<bool> {
    Ok(addon_folder(path).is_some()
        && cache.content(&folder.join(path)).await? == PathContent::Missing)
}

async fn identities<'a>(
    ctx: &AppContext,
    cache: &ChangeCache,
    files: &[(&RelativePath, &'a ObjectKey)],
) -> Result<HashMap<&'a ObjectKey, Identity>> {
    let objects = ctx.store.objects();
    let mut identities = HashMap::new();
    let mut without_mod_ids = Vec::new();

    for (_, key) in files {
        if !objects.exists(key).await? {
            continue;
        }
        let jar = || Ok(objects.open(key)?);
        let mod_ids = cache.jar_contents(key, jar).await?.mod_ids;
        if mod_ids.is_empty() {
            without_mod_ids.push(((*key).clone(), objects.path(key)));
        }
        let identity = Identity {
            mod_ids,
            modrinth_project: None,
        };
        identities.insert(*key, identity);
    }
    for (key, found) in cache.on_modrinth(ctx, &without_mod_ids).await? {
        if let Some((_, identity)) = identities.iter_mut().find(|(known, _)| ***known == key) {
            identity.modrinth_project = Some(found.project.id.0);
        }
    }

    Ok(identities)
}
