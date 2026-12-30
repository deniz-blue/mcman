use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

use mcman_edit::instance::DISABLED_SUFFIX;
use mcman_io::relative_path::RelativePath;
use mcman_store::ObjectKey;
use miette::Result;

use crate::{
    install::path_content::PathContent,
    pull::{cache::ChangeCache, change::Event, folder::addon_folder, identify::IdentifiedJar},
};
use mcman_resolve::{context::AppContext, package_cache::object_file::ObjectFile};

pub struct DeletedFile {
    pub path: RelativePath,
    pub in_next_build: RelativePath,
}

impl DeletedFile {
    pub fn event(&self, folder: &Path) -> Event {
        let mut disabled = folder.join(&self.path).into_os_string();
        disabled.push(DISABLED_SUFFIX);

        if Path::new(&disabled).is_file() {
            Event::Disabled
        } else {
            Event::Removed
        }
    }
}

/// Addons that `folder` no longer has and that the next build would bring back under another name.
pub(crate) async fn deleted_files_the_pack_renamed<'a>(
    ctx: &AppContext,
    cache: &ChangeCache,
    folder: &Path,
    recorded: &[ObjectFile],
    next_build: impl IntoIterator<Item = (&'a RelativePath, &'a ObjectKey)>,
) -> Result<Vec<DeletedFile>> {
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
    let jars = jars(ctx, cache, &both).await?;
    let renamed = deleted.iter().filter_map(|(path, key)| {
        let jar = jars.get(key)?;
        let (in_next_build, _) = arriving.iter().find(|(other, other_key)| {
            addon_folder(other) == addon_folder(path)
                && jars
                    .get(other_key)
                    .is_some_and(|other| jar.is_same_addon_as(other))
        })?;

        Some(DeletedFile {
            path: (*path).clone(),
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

async fn jars<'a>(
    ctx: &AppContext,
    cache: &ChangeCache,
    files: &[(&RelativePath, &'a ObjectKey)],
) -> Result<HashMap<&'a ObjectKey, IdentifiedJar>> {
    let objects = ctx.store.objects();
    let mut jars = HashMap::new();
    let mut without_mod_ids = Vec::new();

    for (_, key) in files {
        if !objects.exists(key).await? {
            continue;
        }
        let jar = cache.installed_jar(ctx, key).await?;
        if jar.mod_ids.is_empty() {
            without_mod_ids.push(((*key).clone(), objects.path(key)));
        }
        jars.insert(*key, jar);
    }
    for (key, found) in cache.on_modrinth(ctx, &without_mod_ids).await? {
        if let Some(jar) = jars.get_mut(&key) {
            jar.on_modrinth = Some(found);
        }
    }

    Ok(jars)
}
