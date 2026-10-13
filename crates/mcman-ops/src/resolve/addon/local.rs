use std::path::{Path, PathBuf};

use mcman_io::{
    fs::{is_executable, FsError},
    location::Location,
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{file::FileAddon, folder::FolderAddon},
    package::{local::LocalFile, PackageContents},
};

use crate::{
    context::AppContext,
    package_cache::download::copy_into_store,
    resolve::{ProviderError, Resolved},
};

pub async fn resolve_file(
    ctx: &AppContext,
    manifest: &Location,
    addon: &FileAddon,
) -> Result<Resolved<FileAddon>, ProviderError> {
    let file = local_file(ctx, manifest, &addon.from, addon.path.clone()).await?;

    Ok(Resolved::new(
        addon.clone(),
        PackageContents::Local(vec![file]).into(),
    ))
}

pub async fn resolve_folder(
    ctx: &AppContext,
    manifest: &Location,
    addon: &FolderAddon,
) -> Result<Resolved<FolderAddon>, ProviderError> {
    let folder = local_path(manifest, &addon.from)?;
    let mut files = Vec::new();

    for path in files_under(&folder).await? {
        let inside = path
            .strip_prefix(&folder)
            .expect("files_under only lists paths under the folder");
        let destination = RelativePath::parse(&inside.to_string_lossy())?;
        files.push(local_file(ctx, manifest, &addon.from.join(inside), destination).await?);
    }

    Ok(Resolved::new(
        addon.clone(),
        PackageContents::Local(files).into(),
    ))
}

async fn local_file(
    ctx: &AppContext,
    manifest: &Location,
    from: &Path,
    path: RelativePath,
) -> Result<LocalFile, ProviderError> {
    let source = local_path(manifest, from)?;
    let found = tokio::fs::metadata(&source)
        .await
        .map_err(FsError::wrap("read", &source))?;
    let (checksums, _) = copy_into_store(ctx, &Location::Path(source), None).await?;

    Ok(LocalFile {
        from: from.to_owned(),
        path,
        checksums,
        executable: is_executable(&found),
    })
}

fn local_path(manifest: &Location, from: &Path) -> Result<PathBuf, ProviderError> {
    match manifest.join(&from.to_string_lossy())? {
        Location::Path(path) => Ok(path),
        Location::Url(_) => Err(ProviderError::LocalFileOfRemoteManifest),
    }
}

async fn files_under(folder: &Path) -> Result<Vec<PathBuf>, FsError> {
    let mut files = Vec::new();
    let mut pending = vec![folder.to_owned()];

    while let Some(directory) = pending.pop() {
        let mut entries = tokio::fs::read_dir(&directory)
            .await
            .map_err(FsError::wrap("read", &directory))?;

        while let Some(entry) = entries
            .next_entry()
            .await
            .map_err(FsError::wrap("read", &directory))?
        {
            let path = entry.path();
            let found = tokio::fs::metadata(&path)
                .await
                .map_err(FsError::wrap("read", &path))?;

            if found.is_dir() {
                pending.push(path);
            } else {
                files.push(path);
            }
        }
    }

    files.sort();
    Ok(files)
}
