use std::path::{Path, PathBuf};

use async_trait::async_trait;
use mcman_io::{
    fs::{files_under, GIT_DIRECTORY},
    location::Location,
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{file::FileAddon, folder::FolderAddon, AddonSource},
    lockfile::File,
};
use url::Url;

use crate::{
    addon::{ResolveAddon, ResolveContext, ResolvedAddon},
    error::ProviderError,
};

#[async_trait]
impl ResolveAddon for FileAddon {
    async fn resolve(&self, context: &ResolveContext<'_>) -> Result<ResolvedAddon, ProviderError> {
        let path = self.path.clone();
        let file = context.local_file(Path::new(""), &self.from, path).await?;
        let file = File {
            url: self.url.as_ref().map(Url::to_string),
            ..file
        };

        Ok(ResolvedAddon::new(
            AddonSource::File(self.clone()),
            vec![file],
        ))
    }
}

#[async_trait]
impl ResolveAddon for FolderAddon {
    async fn resolve(&self, context: &ResolveContext<'_>) -> Result<ResolvedAddon, ProviderError> {
        let folder = context.local_path(&self.from)?;
        let mut files = Vec::new();

        for path in files_under(&folder, &[GIT_DIRECTORY])? {
            let inside = path
                .strip_prefix(&folder)
                .expect("files_under only lists paths under the folder");
            let destination = RelativePath::parse(&inside.to_string_lossy())?;
            files.push(context.local_file(&self.from, inside, destination).await?);
        }

        Ok(ResolvedAddon::new(AddonSource::Folder(self.clone()), files))
    }
}

impl ResolveContext<'_> {
    async fn local_file(
        &self,
        folder: &Path,
        from: &Path,
        path: RelativePath,
    ) -> Result<File, ProviderError> {
        let source = self.local_path(&folder.join(from))?;
        let (checksums, _) = self
            .this_run
            .copy_into_store(self.app, &Location::Path(source), None)
            .await?;

        Ok(File {
            checksums: Some(checksums),
            ..File::at(path)
        })
    }

    fn local_path(&self, from: &Path) -> Result<PathBuf, ProviderError> {
        match self.manifest.join(&from.to_string_lossy())? {
            Location::Path(path) => Ok(path),
            Location::Url(_) => Err(ProviderError::LocalFileOfRemoteManifest),
        }
    }
}
