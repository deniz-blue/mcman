use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
    time::SystemTime,
};

use mcman_io::fs::{is_executable, metadata_if_exists, FsError};
use mcman_store::ObjectKey;
use miette::{IntoDiagnostic, Result};

use crate::{
    context::AppContext,
    install::PathContent,
    pull::identify::{jar_contents, on_modrinth, JarContents, OnModrinth},
};

#[derive(Default)]
pub struct ChangeCache {
    files: Mutex<HashMap<PathBuf, SeenFile>>,
    on_modrinth: Mutex<HashMap<ObjectKey, Option<OnModrinth>>>,
    jars: Mutex<HashMap<ObjectKey, JarContents>>,
}

#[derive(Clone)]
struct SeenFile {
    length: u64,
    modified: SystemTime,
    key: ObjectKey,
}

impl ChangeCache {
    pub(crate) async fn content(&self, path: &Path) -> Result<PathContent> {
        let Some(found) = metadata_if_exists(path).await? else {
            return Ok(PathContent::Missing);
        };
        if !found.is_file() {
            return Ok(PathContent::NotAFile);
        }
        let length = found.len();
        let modified = found.modified().into_diagnostic()?;
        let executable = is_executable(&found);

        let seen = locked(&self.files).get(path).cloned();
        let key = match seen {
            Some(seen) if seen.length == length && seen.modified == modified => seen.key,
            _ => ObjectKey::of_file(path).await?,
        };
        let seen = SeenFile {
            length,
            modified,
            key: key.clone(),
        };
        locked(&self.files).insert(path.to_owned(), seen);

        Ok(PathContent::File { key, executable })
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
