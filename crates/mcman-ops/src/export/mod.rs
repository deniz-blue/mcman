pub mod curseforge;
pub(crate) mod loaders;
pub mod mrpack;
pub mod packweave;
pub mod packwiz;
pub mod unsup;

use mcman_modpack::TextFile;
use miette::Result;

use crate::{context::AppContext, package_cache::ObjectFile};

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
