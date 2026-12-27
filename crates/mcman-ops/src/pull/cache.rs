use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
};

use mcman_io::fs::FsError;
use mcman_store::ObjectKey;
use miette::Result;

use crate::{
    context::AppContext,
    install::{PathContent, SeenFiles},
    pull::identify::{jar_contents, on_modrinth, JarContents, OnModrinth},
};

#[derive(Default)]
pub struct ChangeCache {
    pub(crate) files: SeenFiles,
    on_modrinth: Mutex<HashMap<ObjectKey, Option<OnModrinth>>>,
    jars: Mutex<HashMap<ObjectKey, JarContents>>,
}

impl ChangeCache {
    pub(crate) async fn content(&self, path: &Path) -> Result<PathContent> {
        self.files.content(path).await
    }

    pub(crate) async fn on_modrinth(
        &self,
        ctx: &AppContext,
        files: &[(ObjectKey, PathBuf)],
    ) -> Result<HashMap<ObjectKey, OnModrinth>> {
        let unasked: Vec<(ObjectKey, PathBuf)> = {
            let known = locked(&self.on_modrinth);
            files
                .iter()
                .filter(|(key, _)| !known.contains_key(key))
                .cloned()
                .collect()
        };
        let mut answers = on_modrinth(ctx, &unasked).await?;

        let mut known = locked(&self.on_modrinth);
        for (key, _) in unasked {
            let answer = answers.remove(&key);
            known.insert(key, answer);
        }

        Ok(files
            .iter()
            .filter_map(|(key, _)| Some((key.clone(), known.get(key)?.clone()?)))
            .collect())
    }

    pub(crate) async fn jar_contents(
        &self,
        key: &ObjectKey,
        open: impl FnOnce() -> Result<std::fs::File>,
    ) -> Result<JarContents> {
        if let Some(known) = locked(&self.jars).get(key) {
            return Ok(known.clone());
        }
        let contents = jar_contents(open()?).await?;
        locked(&self.jars).insert(key.clone(), contents.clone());

        Ok(contents)
    }
}

pub(crate) fn open_jar(path: &Path) -> Result<std::fs::File> {
    Ok(std::fs::File::open(path).map_err(FsError::wrap("could not read", path))?)
}

fn locked<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}
