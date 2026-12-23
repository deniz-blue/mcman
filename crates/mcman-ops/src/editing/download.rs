use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use mcman_edit::Release;
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_output::TaskHandle;
use mcman_store::ObjectKey;
use miette::{bail, miette, IntoDiagnostic, Result};

use crate::{context::AppContext, package_cache::download::download_into_store};

const ZIP_ENDINGS: [&str; 3] = [".jar", ".zip", ".mrpack"];
const ZIP_START: &[u8] = b"PK";

fn plain_file_name(name: &str) -> Result<String> {
    let parsed = RelativePath::parse(name)
        .ok()
        .filter(|_| !name.contains(['/', '\\']));

    parsed
        .map(|path| path.to_string())
        .ok_or_else(|| miette!("`{name}` is not a file name"))
}

fn expected_checksums(release: &Release) -> Result<Option<Checksums>> {
    if release.sha512.is_empty() {
        return Ok(None);
    }
    let digest = release.sha512.clone();
    let checksums = Checksums::new(ChecksumAlgorithm::Sha512, digest).into_diagnostic()?;

    Ok(Some(checksums))
}

fn is_a_zip(ctx: &AppContext, key: &ObjectKey) -> Result<bool> {
    let mut start = [0; ZIP_START.len()];
    let mut file = ctx.store.objects().open(key).into_diagnostic()?;

    Ok(file.read_exact(&mut start).is_ok() && start == ZIP_START)
}

pub async fn download_release(
    ctx: &AppContext,
    release: &Release,
    folder: &Path,
) -> Result<PathBuf> {
    if release.url.is_empty() || release.file_name.is_empty() {
        bail!("{} has no file to download here", release.version_number);
    }
    let name = plain_file_name(&release.file_name)?;
    let destination = folder.join(&name);
    if fs::symlink_metadata(&destination).is_ok() {
        bail!("{name} is already there");
    }
    let expected = expected_checksums(release)?;
    let task = TaskHandle::silent();
    let (_, stored) = download_into_store(
        &ctx.http,
        &ctx.store,
        &release.url,
        None,
        expected.as_ref(),
        task,
    )
    .await?;
    let should_be_a_zip = ZIP_ENDINGS.iter().any(|end| name.ends_with(end));
    if should_be_a_zip && !is_a_zip(ctx, &stored.key)? {
        bail!("{} gave something that isn't {name}", release.url);
    }
    let objects = ctx.store.objects();
    objects
        .copy_new(&stored.key, &destination)
        .await
        .into_diagnostic()?;

    Ok(destination)
}
