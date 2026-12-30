use std::path::{Path, PathBuf};

use async_trait::async_trait;
use mcman_io::{
    fs::{files_under, is_executable, metadata, GIT_DIRECTORY},
    location::Location,
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{file::FileAddon, folder::FolderAddon, AddonSource},
    package::{
        folder::{PinnedFile, PinnedFolder},
        source::PinnedInput,
        ResolvedPackage,
    },
};

use crate::resolve::{
    addon::{ResolveAddon, ResolveContext, ResolvedAddon},
    error::ProviderError,
    Resolved,
};

#[async_trait]
impl ResolveAddon for FileAddon {
    async fn resolve(&self, context: &ResolveContext<'_>) -> Result<ResolvedAddon, ProviderError> {
        let path = self.path.clone();
        let file = context.local_file(Path::new(""), &self.from, path).await?;
        let file = PinnedFile {
            url: self.url.clone(),
            ..file
        };
        let resolved = AddonSource::File(self.clone());

        Ok(of_local_files(resolved, String::new(), vec![file]))
    }
}

#[async_trait]
impl ResolveAddon for FolderAddon {
    async fn resolve(&self, context: &ResolveContext<'_>) -> Result<ResolvedAddon, ProviderError> {
        let folder = context.local_path(&self.from)?;
        let mut files = Vec::new();

        for path in files_under(&folder, &[GIT_DIRECTORY]).await? {
            let inside = path
                .strip_prefix(&folder)
                .expect("files_under only lists paths under the folder");
            let destination = RelativePath::parse(&inside.to_string_lossy())?;
            files.push(context.local_file(&self.from, inside, destination).await?);
        }

        let location = self.from.to_string_lossy().into_owned();
        let resolved = AddonSource::Folder(self.clone());

        Ok(of_local_files(resolved, location, files))
    }
}

fn of_local_files(
    resolved: AddonSource,
    location: String,
    files: Vec<PinnedFile>,
) -> ResolvedAddon {
    let folder = PinnedFolder { location, files };
    let package = ResolvedPackage::of_inputs(vec![PinnedInput::Folder(folder)]);

    Resolved::new(resolved, package)
}

impl ResolveContext<'_> {
    async fn local_file(
        &self,
        folder: &Path,
        from: &Path,
        path: RelativePath,
    ) -> Result<PinnedFile, ProviderError> {
        let source = self.local_path(&folder.join(from))?;
        let found = metadata(&source).await?;
        let (checksums, _) = self
            .this_run
            .copy_into_store(self.app, &Location::Path(source), None)
            .await?;

        Ok(PinnedFile {
            path_in_folder: from.to_owned(),
            destination: path,
            checksums,
            executable: is_executable(&found),
            url: None,
        })
    }

    fn local_path(&self, from: &Path) -> Result<PathBuf, ProviderError> {
        match self.manifest.join(&from.to_string_lossy())? {
            Location::Path(path) => Ok(path),
            Location::Url(_) => Err(ProviderError::LocalFileOfRemoteManifest),
        }
    }
}
