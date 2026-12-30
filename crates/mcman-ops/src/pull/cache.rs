use std::{
    collections::HashMap,
    fs::File,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
};

use mcman_io::fs::FsError;
use mcman_store::ObjectKey;
use miette::Result;

use crate::{
    context::AppContext,
    install::{path_content::PathContent, seen_files::SeenFiles},
    pull::identify::{on_modrinth, IdentifiedJar, OnModrinth},
};

#[derive(Default)]
pub struct ChangeCache {
    pub(crate) files: SeenFiles,
    on_modrinth: Mutex<HashMap<ObjectKey, Option<OnModrinth>>>,
    jars: Mutex<HashMap<ObjectKey, IdentifiedJar>>,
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

    pub(crate) async fn installed_jar(
        &self,
        ctx: &AppContext,
        key: &ObjectKey,
    ) -> Result<IdentifiedJar> {
        self.jar(key, || Ok(ctx.store.objects().open(key)?)).await
    }

    pub(crate) async fn jar(
        &self,
        key: &ObjectKey,
        open: impl FnOnce() -> Result<File>,
    ) -> Result<IdentifiedJar> {
        if let Some(known) = locked(&self.jars).get(key) {
            return Ok(known.clone());
        }
        let jar = IdentifiedJar::read(open()?).await?;
        locked(&self.jars).insert(key.clone(), jar.clone());

        Ok(jar)
    }
}

pub(crate) fn open_jar(path: &Path) -> Result<File> {
    Ok(File::open(path).map_err(FsError::wrap("could not read", path))?)
}

fn locked<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}
