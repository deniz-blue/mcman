use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use mcman_io::{
    fs::{canonicalize_if_exists, metadata},
    location::Location,
    relative_path::RelativePath,
};
use mcman_model::{lockfile::lockfile_path, manifest::Include};
use mcman_store::{ObjectKey, StoredObject};
use miette::Result;

use crate::{
    install::{
        installed::{load_installed, InstalledTarget, STATE_FILE_NAME},
        path_content::PathContent,
    },
    pull::{
        cache::ChangeCache,
        folder::files_of_the_pack,
        next_build::NextBuild,
        renamed::{deleted_files_the_pack_renamed, DeletedFile},
        BuiltFolder,
    },
};
use mcman_resolve::{
    context::AppContext, local_sources::path_read_by, package_cache::object_file::ObjectFile,
    project::Project,
};

pub struct ComparedFolder<'a> {
    pub root: PathBuf,
    pub next_build: NextBuild<'a>,
    pub same_as_last_build: HashSet<RelativePath>,
    pub there_before_first_build: HashSet<RelativePath>,
}

pub struct FolderDifferences<'a> {
    pub folder: ComparedFolder<'a>,
    pub deleted: Vec<DeletedFile>,
    pub edited: Vec<ObjectFile>,
    pub added: Vec<ObjectFile>,
}

impl ComparedFolder<'_> {
    pub fn changed_since_last_build<'p>(
        &self,
        files: impl IntoIterator<Item = &'p RelativePath>,
    ) -> bool {
        files
            .into_iter()
            .any(|file| !self.same_as_last_build.contains(file))
    }
}

pub async fn compare<'a>(
    ctx: &AppContext,
    cache: &ChangeCache,
    project: &Project,
    built: &BuiltFolder,
    next_build: NextBuild<'a>,
) -> Result<FolderDifferences<'a>> {
    let root = canonicalize_if_exists(&built.folder)
        .await?
        .unwrap_or_else(|| built.folder.clone());
    let new = files_mcman_did_not_install(project, built, &root).await?;
    let record = &built.record;
    let (mut deleted, mut edited, mut added) = (Vec::new(), Vec::new(), Vec::new());

    for recorded in &record.files {
        let Some(installed) = next_build.files.get(&recorded.path) else {
            continue;
        };
        match cache.content(&root.join(&recorded.path)).await? {
            PathContent::Missing => deleted.push(DeletedFile {
                path: recorded.path.clone(),
                in_next_build: recorded.path.clone(),
            }),
            PathContent::File { key, executable }
                if key != recorded.object.key && key != installed.content.key =>
            {
                edited.push(file_in(&root, &recorded.path, key, executable).await?);
            }
            PathContent::File { .. } | PathContent::NotAFile => {}
        }
    }
    let next_keys = next_build
        .files
        .iter()
        .map(|(path, file)| (path, &file.content.key));
    let renamed = deleted_files_the_pack_renamed(ctx, cache, &root, &record.files, next_keys);
    deleted.extend(renamed.await?);
    for path in new {
        let PathContent::File { key, executable } = cache.content(&root.join(&path)).await? else {
            continue;
        };
        match next_build.files.get(&path) {
            Some(installed) if installed.content.key == key => {}
            Some(_) => edited.push(file_in(&root, &path, key, executable).await?),
            None => added.push(file_in(&root, &path, key, executable).await?),
        }
    }

    let there_before_first_build = edited
        .iter()
        .chain(&added)
        .filter(|file| record.was_there_before_first_build(&file.path, &file.object.key))
        .map(|file| file.path.clone())
        .collect();
    let folder = ComparedFolder {
        same_as_last_build: same_as_last_build(record, &next_build),
        there_before_first_build,
        root,
        next_build,
    };

    Ok(FolderDifferences {
        folder,
        deleted,
        edited,
        added,
    })
}

fn same_as_last_build(record: &InstalledTarget, next_build: &NextBuild) -> HashSet<RelativePath> {
    next_build
        .files
        .iter()
        .filter(|(path, file)| record.key_at_last_build(path) == Some(&file.content.key))
        .map(|(path, _)| path.clone())
        .collect()
}

async fn file_in(
    root: &Path,
    path: &RelativePath,
    key: ObjectKey,
    executable: bool,
) -> Result<ObjectFile> {
    let size = metadata(&root.join(path)).await?.len();

    Ok(ObjectFile {
        path: path.clone(),
        object: StoredObject { key, size },
        executable,
    })
}

async fn files_mcman_did_not_install(
    project: &Project,
    built: &BuiltFolder,
    root: &Path,
) -> Result<Vec<RelativePath>> {
    let excluded = excluded_paths(project, root).await?;
    let installed = recorded_paths(project, built).await?;
    let found = files_of_the_pack(root, excluded).await?;

    Ok(found
        .into_iter()
        .filter(|file| !installed.contains(&root.join(file)))
        .collect())
}

async fn recorded_paths(project: &Project, built: &BuiltFolder) -> Result<HashSet<PathBuf>> {
    let installed = load_installed(&project.manifest_path).await?;
    let folders = installed
        .targets
        .iter()
        .map(|record| (project.directory().join(&record.root), record))
        .chain([(built.folder.clone(), &built.record)]);
    let mut paths = HashSet::new();

    for (folder, record) in folders {
        let folder = canonicalize_if_exists(&folder).await?.unwrap_or(folder);
        paths.extend(record.files.iter().map(|file| folder.join(&file.path)));
    }

    Ok(paths)
}

async fn excluded_paths(project: &Project, folder: &Path) -> Result<Vec<PathBuf>> {
    let directory = project.directory();
    let mut paths: Vec<PathBuf> = vec![
        project.manifest_path.clone(),
        lockfile_path(&project.manifest_path),
        project.manifest_path.with_file_name(STATE_FILE_NAME),
    ];

    for flat in &project.flat.targets {
        if let Some(path) = &flat.target.path {
            paths.push(directory.join(path_clean::clean(path)));
        }
        let addons = flat.scope.addons().map(|(addon, _)| &addon.value.source);
        let inputs = flat
            .scope
            .packages()
            .flat_map(|(package, _)| package.value.inputs.iter().map(|input| &input.value.source));
        let read = addons.chain(inputs).filter_map(path_read_by);
        paths.extend(read.map(|path| directory.join(path)));
        for include in &flat.scope.includes {
            let Some(location) = include.value.pack().location() else {
                continue;
            };
            if let Location::Path(path) =
                Location::Path(project.manifest_path.clone()).join(&location.to_string())?
            {
                if matches!(include.value, Include::Packwiz(_) | Include::Packweave(_)) {
                    paths.extend(path.parent().map(PathBuf::from));
                }
                paths.push(path);
            }
        }
    }

    let mut excluded = Vec::new();
    for path in paths {
        let path = path_clean::clean(path);
        excluded.extend(canonicalize_if_exists(&path).await?);
    }
    excluded.retain(|path| !folder.starts_with(path));

    Ok(excluded)
}
