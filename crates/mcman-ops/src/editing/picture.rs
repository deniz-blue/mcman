use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

use miette::{miette, IntoDiagnostic, Result};
use tokio::task::spawn_blocking;

use crate::context::AppContext;

const KEY_PREFIX: &str = "picture:";
const LARGEST_PICTURE: u64 = 8 * 1024 * 1024;
const CACHE_LIMIT: u64 = 150 * 1024 * 1024;

pub async fn picture_bytes(ctx: &AppContext, url: &str) -> Result<Vec<u8>> {
    let cache = ctx.store.http_cache_path();
    let key = format!("{KEY_PREFIX}{url}");
    let held = {
        let (cache, key) = (cache.clone(), key.clone());
        spawn_blocking(move || cacache::read_sync(cache, key))
    };
    if let Ok(bytes) = held.await.into_diagnostic()? {
        return Ok(bytes);
    }
    let bytes = downloaded(ctx, url).await?;
    let kept = bytes.clone();
    spawn_blocking(move || {
        prune_once(&cache, CACHE_LIMIT);
        cacache::write_sync(cache, key, kept)
    })
    .await
    .into_diagnostic()?
    .into_diagnostic()?;

    Ok(bytes)
}

async fn downloaded(ctx: &AppContext, url: &str) -> Result<Vec<u8>> {
    let response = ctx.http.get(url).send().await.into_diagnostic()?;
    let mut response = response.error_for_status().into_diagnostic()?;
    let mut bytes = Vec::new();

    while let Some(chunk) = response.chunk().await.into_diagnostic()? {
        bytes.extend_from_slice(&chunk);
        if bytes.len() as u64 > LARGEST_PICTURE {
            return Err(miette!("{url} is too large to show"));
        }
    }

    Ok(bytes)
}

fn prune_once(cache: &Path, limit: u64) {
    static PRUNED: AtomicBool = AtomicBool::new(false);

    if !PRUNED.swap(true, Ordering::Relaxed) {
        prune(cache, limit);
    }
}

fn prune(cache: &Path, limit: u64) {
    let mut pictures: Vec<cacache::Metadata> = cacache::list_sync(cache)
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.key.starts_with(KEY_PREFIX))
        .collect();
    pictures.sort_by_key(|entry| std::cmp::Reverse(entry.time));
    let mut total = 0;

    for picture in pictures {
        total += picture.size as u64;
        if total > limit {
            let forget = cacache::RemoveOpts::new().remove_fully(true);
            let _ = forget.remove_sync(cache, &picture.key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pruning_drops_the_oldest_pictures_and_nothing_else() {
        let folder = tempfile::tempdir().unwrap();
        let cache = folder.path();
        let held = |key: &str| cacache::read_sync(cache, key).is_ok();
        let write = |key: &str, time: u128, size: usize| {
            let options = cacache::WriteOpts::new().time(time).size(size);
            let mut writer = options.open_sync(cache, key).unwrap();
            std::io::Write::write_all(&mut writer, &vec![key.len() as u8; size]).unwrap();
            writer.commit().unwrap();
        };
        write("picture:old", 1, 60);
        write("picture:newer", 2, 60);
        write("an answer from an API", 0, 60);

        prune(cache, 100);

        assert!(!held("picture:old"));
        assert!(held("picture:newer"));
        assert!(held("an answer from an API"));
    }
}
