use std::{
    fs,
    path::{Path, PathBuf},
};

use mcman_edit::ProjectVersion;
use mcman_io::relative_path::RelativePath;
use mcman_output::TaskHandle;
use miette::{bail, miette, IntoDiagnostic, Result};

use mcman_resolve::{
    context::AppContext,
    package_cache::download::{download_into_store, is_a_zip},
};

const ZIP_ENDINGS: [&str; 3] = [".jar", ".zip", ".mrpack"];

fn plain_file_name(name: &str) -> Result<String> {
    let parsed = RelativePath::parse(name)
        .ok()
        .filter(|_| !name.contains(['/', '\\']));

    parsed
        .map(|path| path.to_string())
        .ok_or_else(|| miette!("`{name}` is not a file name"))
}

pub async fn download_release(
    ctx: &AppContext,
    release: &ProjectVersion,
    folder: &Path,
) -> Result<PathBuf> {
    let offered = release.file.as_ref();
    let Some((file, url)) = offered.and_then(|file| Some((file, file.url.as_deref()?))) else {
        bail!("{} has no file to download here", release.number);
    };
    let name = plain_file_name(&file.path.to_string())?;
    let destination = folder.join(&name);
    if fs::symlink_metadata(&destination).is_ok() {
        bail!("{name} is already there");
    }
    let task = TaskHandle::silent();
    let (_, stored) = download_into_store(ctx, url, None, file.checksums.as_ref(), task).await?;
    let should_be_a_zip = ZIP_ENDINGS.iter().any(|end| name.ends_with(end));
    if should_be_a_zip && !is_a_zip(ctx, &stored.key)? {
        bail!("{url} gave something that isn't {name}");
    }
    let objects = ctx.store.objects();
    objects
        .copy_new(&stored.key, &destination)
        .await
        .into_diagnostic()?;

    Ok(destination)
}
