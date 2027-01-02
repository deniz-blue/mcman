use std::{collections::HashSet, path::Path};

use mcman_io::{checksum::ChecksumAlgorithm, fs::read_text_if_exists, relative_path::RelativePath};
use mcman_modpack::unsup::{
    blob_path, code_of_update, update_path, UnsupBootstrap, UnsupEnv, UnsupFile, UnsupPack,
    UnsupVersion, BOOTSTRAP_JSON,
};
use miette::{bail, miette, IntoDiagnostic, Result, WrapErr};

use crate::project::targets::SelectedTarget;
use crate::{export::store_texts, install::installed::InstalledTarget};
use mcman_check::target_file::TargetFile;
use mcman_resolve::{context::AppContext, package_cache::object_file::ObjectFile};

pub async fn export(
    ctx: &AppContext,
    target: SelectedTarget<'_, '_>,
    files: &[TargetFile],
    folder: &Path,
) -> Result<(UnsupVersion, Vec<ObjectFile>)> {
    let published = published_bootstrap(folder).await?;
    let mut output = match &published {
        Some(published) => published_updates(ctx, folder, published.version.code).await?,
        None => Vec::new(),
    };

    let mut listed = Vec::with_capacity(files.len());
    let mut blobs = HashSet::new();

    for file in files {
        if file.meta.overwrite == Some(false) {
            bail!(
                "{} has `meta:overwrite=#false`, but unsup has no way to say that",
                file.declared_by
            );
        }

        let cached = file.cached_at_path()?;
        let hash = ctx
            .store
            .objects()
            .digest(&cached.object.key, ChecksumAlgorithm::Sha256)
            .await?;
        let url = file
            .contents
            .download()
            .map(|download| download.url.clone());

        if url.is_none() && blobs.insert(hash.clone()) {
            output.push(ObjectFile {
                path: RelativePath::parse(&blob_path(&hash))?,
                object: cached.object.clone(),
                executable: false,
            });
        }

        listed.push(UnsupFile {
            path: file.path.to_string(),
            hash,
            size: cached.object.size,
            url,
            envs: UnsupEnv::of_side(file.meta.side()),
        });
    }

    let meta = &target.declared.scope.meta;
    let version_name = meta.get("version").map(String::as_str);
    let pack_name = meta.pack_name(&target.locked.name);
    let pack = UnsupPack::next_version(published.as_ref(), pack_name, version_name, listed)
        .into_diagnostic()?;

    output.extend(store_texts(ctx, pack.texts).await?);

    Ok((pack.version, output))
}

pub async fn version_missing_from(
    folder: &Path,
    built_before: &InstalledTarget,
) -> Result<Option<u32>> {
    let paths: Vec<String> = built_before
        .files
        .iter()
        .map(|file| file.path.to_string())
        .collect();

    if !paths.iter().any(|path| path == BOOTSTRAP_JSON)
        || published_bootstrap(folder).await?.is_some()
    {
        return Ok(None);
    }

    let latest = paths.iter().filter_map(|path| code_of_update(path)).max();

    Ok(Some(latest.unwrap_or(1)))
}

async fn published_bootstrap(folder: &Path) -> Result<Option<UnsupBootstrap>> {
    let path = folder.join(BOOTSTRAP_JSON);
    let Some(text) = read_text_if_exists(&path).await? else {
        return Ok(None);
    };

    serde_json::from_str(&text)
        .into_diagnostic()
        .wrap_err_with(|| {
            format!(
                "`{}` is not a bootstrap manifest mcman wrote, so it cannot tell what players have",
                path.display()
            )
        })
        .map(Some)
}

async fn published_updates(
    ctx: &AppContext,
    folder: &Path,
    latest: u32,
) -> Result<Vec<ObjectFile>> {
    let mut updates = Vec::new();

    for code in 2..=latest {
        let path = update_path(code);
        let text = read_text_if_exists(&folder.join(&path))
            .await?
            .ok_or_else(|| {
                miette!(
                    help = "Restore it, or delete `bootstrap.json` to start over at version 1.",
                    "`{}` is missing, so players on version {} could not update",
                    folder.join(&path).display(),
                    code - 1
                )
            })?;

        updates.push(ObjectFile {
            path: RelativePath::parse(&path)?,
            object: ctx.store.objects().put_bytes(text.as_bytes()).await?,
            executable: false,
        });
    }

    Ok(updates)
}
