use std::path::{Path, PathBuf};

use mcman_io::{
    fs::{files_under, is_executable, FsError},
    location::Location,
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{file::FileAddon, folder::FolderAddon},
    package::{
        local::{LocalFile, LocalFiles},
        FileSource,
    },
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
    let file = local_file(
        ctx,
        manifest,
        Path::new(""),
        &addon.from,
        addon.path.clone(),
    )
    .await?;
    let local = LocalFiles {
        folder: PathBuf::new(),
        files: vec![file],
    };

    Ok(Resolved::new(
        addon.clone(),
        FileSource::LocalFiles(local).into(),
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
        files.push(local_file(ctx, manifest, &addon.from, inside, destination).await?);
    }

    let local = LocalFiles {
        folder: addon.from.clone(),
        files,
    };

    Ok(Resolved::new(
        addon.clone(),
        FileSource::LocalFiles(local).into(),
    ))
}

async fn local_file(
    ctx: &AppContext,
    manifest: &Location,
    folder: &Path,
    from: &Path,
    path: RelativePath,
) -> Result<LocalFile, ProviderError> {
    let source = local_path(manifest, &folder.join(from))?;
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
