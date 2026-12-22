use std::path::{Path, PathBuf};

use mcman_io::{
    fs::{files_under, is_executable, metadata, GIT_DIRECTORY},
    location::Location,
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{file::FileAddon, folder::FolderAddon},
    package::{
        folder::{PinnedFile, PinnedFolder},
        source::PinnedInput,
        ResolvedPackage,
    },
};

use crate::{
    context::AppContext,
    resolve::{FetchedThisRun, ProviderError, Resolved},
};

pub async fn resolve_file(
    ctx: &AppContext,
    manifest: &Location,
    addon: &FileAddon,
    this_run: &FetchedThisRun,
) -> Result<Resolved<FileAddon>, ProviderError> {
    let file = local_file(
        ctx,
        manifest,
        Path::new(""),
        &addon.from,
        addon.path.clone(),
        this_run,
    )
    .await?;
    let local = PinnedFolder {
        location: String::new(),
        files: vec![PinnedFile {
            url: addon.url.clone(),
            ..file
        }],
    };

    Ok(Resolved::new(
        addon.clone(),
        ResolvedPackage::of_inputs(vec![PinnedInput::Folder(local)]),
    ))
}

pub async fn resolve_folder(
    ctx: &AppContext,
    manifest: &Location,
    addon: &FolderAddon,
    this_run: &FetchedThisRun,
) -> Result<Resolved<FolderAddon>, ProviderError> {
    let folder = local_path(manifest, &addon.from)?;
    let mut files = Vec::new();

    for path in files_under(&folder, &[GIT_DIRECTORY]).await? {
        let inside = path
            .strip_prefix(&folder)
            .expect("files_under only lists paths under the folder");
        let destination = RelativePath::parse(&inside.to_string_lossy())?;
        files.push(local_file(ctx, manifest, &addon.from, inside, destination, this_run).await?);
    }

    let local = PinnedFolder {
        location: addon.from.to_string_lossy().into_owned(),
        files,
    };

    Ok(Resolved::new(
        addon.clone(),
        ResolvedPackage::of_inputs(vec![PinnedInput::Folder(local)]),
    ))
}

async fn local_file(
    ctx: &AppContext,
    manifest: &Location,
    folder: &Path,
    from: &Path,
    path: RelativePath,
    this_run: &FetchedThisRun,
) -> Result<PinnedFile, ProviderError> {
    let source = local_path(manifest, &folder.join(from))?;
    let found = metadata(&source).await?;
    let (checksums, _) = this_run
        .copy_into_store(ctx, &Location::Path(source), None)
        .await?;

    Ok(PinnedFile {
        path_in_folder: from.to_owned(),
        destination: path,
        checksums,
        executable: is_executable(&found),
        url: None,
    })
}

fn local_path(manifest: &Location, from: &Path) -> Result<PathBuf, ProviderError> {
    match manifest.join(&from.to_string_lossy())? {
        Location::Path(path) => Ok(path),
        Location::Url(_) => Err(ProviderError::LocalFileOfRemoteManifest),
    }
}
