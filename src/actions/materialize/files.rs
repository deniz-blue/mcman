use std::{fmt::Display, path::Path};

use futures::{stream, StreamExt, TryStreamExt};
use miette::{Context, IntoDiagnostic, Result};

use crate::{
    actions::all_in_store,
    core::{
        fs::{link_or_copy, Placement},
        AppContext, CONCURRENCY,
    },
    lockfile::{Artifact, Locked, LockedTarget},
    output::{format_bytes, TaskHandle, COPIED, LINKED},
    store::ObjectKey,
};

pub async fn materialize(
    ctx: &AppContext,
    root: &Path,
    target: &mut LockedTarget,
    task: &TaskHandle,
) -> Result<()> {
    fetch_missing(ctx, &mut target.addons, task).await?;
    fetch_missing(ctx, &mut target.includes, task).await?;

    for addon in &target.addons {
        place(ctx, root, addon, "use", task).await?;
    }

    for include in &target.includes {
        place(ctx, root, include, "include", task).await?;
    }

    for package in &target.packages {
        for artifact in &package.artifacts {
            place_artifact(ctx, root, artifact).await?;
        }
    }

    Ok(())
}

async fn fetch_missing<D: Sync>(
    ctx: &AppContext,
    entries: &mut [Locked<D>],
    task: &TaskHandle,
) -> Result<()> {
    stream::iter(entries.iter_mut())
        .map(|entry| async move {
            if !entry.artifacts.is_empty() && all_in_store(ctx, &entry.artifacts).await? {
                return Ok(());
            }

            entry.artifacts = fetch(ctx, entry, task).await?;

            Ok::<_, miette::Report>(())
        })
        .buffered(CONCURRENCY)
        .try_collect::<Vec<()>>()
        .await?;

    Ok(())
}

async fn fetch<D>(ctx: &AppContext, entry: &Locked<D>, task: &TaskHandle) -> Result<Vec<Artifact>> {
    let mut artifacts = Vec::new();

    for download in entry.package.downloads() {
        let key = download.run(ctx, task).await?;
        let path = ctx.store.object_path(&key);

        artifacts.push(Artifact {
            path: entry.directory.join(download.destination()),
            hash: key.to_hex(),
            size: size_of(&path).await?,
        });
    }

    Ok(artifacts)
}

async fn place<D: Display>(
    ctx: &AppContext,
    root: &Path,
    entry: &Locked<D>,
    keyword: &str,
    task: &TaskHandle,
) -> Result<()> {
    let name = format!("{keyword} {}", entry.requested);
    let unit = task.task(name.clone());

    let mut copied = false;

    for artifact in &entry.artifacts {
        copied |= place_artifact(ctx, root, artifact).await? == Placement::Copied;
    }

    let tag = if copied { COPIED } else { LINKED };
    let size: u64 = entry.artifacts.iter().map(|artifact| artifact.size).sum();
    unit.finish(tag, name, format_bytes(size));

    Ok(())
}

async fn place_artifact(ctx: &AppContext, root: &Path, artifact: &Artifact) -> Result<Placement> {
    let key = ObjectKey::from_hex(&artifact.hash)?;

    link_or_copy(&ctx.store.object_path(&key), &root.join(&artifact.path)).await
}

async fn size_of(path: &Path) -> Result<u64> {
    let metadata = tokio::fs::metadata(path)
        .await
        .into_diagnostic()
        .wrap_err_with(|| format!("could not measure `{}`", path.display()))?;

    Ok(metadata.len())
}
