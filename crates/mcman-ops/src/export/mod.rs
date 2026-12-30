pub mod curseforge;
pub(crate) mod loaders;
pub mod mrpack;
pub mod packweave;
pub mod packwiz;
pub mod unsup;

use std::{
    fs::File,
    io::{BufWriter, Write},
};

use mcman_io::fs::FsError;
use mcman_modpack::TextFile;
use mcman_store::{ObjectStore, StoredObject};
use miette::Result;

use mcman_resolve::{context::AppContext, package_cache::object_file::ObjectFile};

async fn store_texts(ctx: &AppContext, texts: Vec<TextFile>) -> Result<Vec<ObjectFile>> {
    let mut files = Vec::with_capacity(texts.len());

    for text in texts {
        files.push(ObjectFile {
            object: ctx.store.objects().put_bytes(text.text.as_bytes()).await?,
            path: text.path,
            executable: false,
        });
    }

    Ok(files)
}

async fn store_archive(
    ctx: &AppContext,
    write: impl FnOnce(&ObjectStore, BufWriter<File>) -> Result<BufWriter<File>> + Send + 'static,
) -> Result<StoredObject> {
    let directory = ctx.store.tmp()?;
    let archive = directory.path().join("pack.zip");
    let objects = ctx.store.objects().clone();
    let written = archive.clone();
    tokio::task::spawn_blocking(move || -> Result<()> {
        let file = File::create(&written).map_err(FsError::wrap("could not create", &written))?;
        write(&objects, BufWriter::new(file))?
            .flush()
            .map_err(FsError::wrap("could not write to", &written))?;

        Ok(())
    })
    .await
    .expect("writing a pack archive should not panic")?;

    Ok(ctx.store.objects().put(&archive).await?)
}
