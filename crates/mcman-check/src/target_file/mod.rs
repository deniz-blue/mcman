use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::OptionalInstall,
    lockfile::{LockedTarget, PackageEntry},
    manifest::{EntryNodeKind, TargetType},
    package::source::download::Download,
};
use mcman_types::Side;
use miette::{miette, Result};

use mcman_resolve::package_cache::{object_file::ObjectFile, CachedPackages};

pub mod merge;

#[derive(Debug)]
pub struct TargetFile {
    pub path: RelativePath,
    pub side: Side,
    pub overwrite: Option<bool>,
    pub display_name: Option<String>,
    pub metafile: Option<String>,
    pub optional: Option<OptionalInstall>,
    pub kind: EntryNodeKind,
    pub declared_by: String,
    pub declaring_directory: RelativePath,
    pub contents: TargetFileContents,
}

#[derive(Debug)]
pub enum TargetFileContents {
    Download {
        download: Download,
        cached: Option<ObjectFile>,
    },
    Cached {
        file: ObjectFile,
        download: Option<Download>,
    },
}

impl TargetFile {
    pub fn of_target(
        kind: TargetType,
        target: &LockedTarget,
        cached: &CachedPackages,
    ) -> Result<Vec<Self>> {
        let per_entry = target
            .package_entries(kind.side())
            .map(|entry| Self::of_package(&entry, cached))
            .collect::<Result<Vec<_>>>()?;

        Ok(merge::one_file_per_path(
            per_entry.into_iter().flatten().collect(),
            kind.is_pack(),
            matches!(kind, TargetType::Packwiz { .. }),
        )?)
    }

    pub fn metafile_name(&self) -> &str {
        let slug = || {
            let origin = self.contents.download()?.modrinth.as_ref()?;

            origin.project_slug.as_deref()
        };

        self.metafile
            .as_deref()
            .or_else(slug)
            .or_else(|| self.path.file_stem())
            .unwrap_or_default()
    }

    pub fn cached_at_path(&self) -> Result<ObjectFile> {
        let cached = self.contents.cached().ok_or_else(|| {
            miette!(
                "`{}` of {} is not in the cache",
                self.path,
                self.declared_by
            )
        })?;

        Ok(ObjectFile {
            path: self.path.clone(),
            ..cached.clone()
        })
    }

    fn of_package(entry: &PackageEntry<'_>, cached: &CachedPackages) -> Result<Vec<Self>> {
        let placed = |path: &RelativePath, contents| Self {
            path: entry.directory.join(path),
            side: entry.package.meta.side,
            overwrite: entry.package.meta.overwrite,
            display_name: entry.package.meta.display_name.clone(),
            metafile: entry.package.meta.metafile.clone(),
            optional: entry.package.meta.optional.clone(),
            kind: entry.kind,
            declared_by: entry.label.clone(),
            declaring_directory: entry.directory.clone(),
            contents,
        };

        if let Some(downloads) = entry.package.plain_downloads() {
            return Ok(downloads
                .into_iter()
                .map(|download| {
                    let contents = TargetFileContents::Download {
                        download: download.clone(),
                        cached: cached.find_file(entry, &download.path).cloned(),
                    };
                    placed(&download.path, contents)
                })
                .collect());
        }

        Ok(cached
            .files_of(entry)?
            .iter()
            .map(|file| {
                let contents = TargetFileContents::Cached {
                    file: file.clone(),
                    download: entry.package.download_of_local_file(&file.path),
                };
                placed(&file.path, contents)
            })
            .collect())
    }
}

impl TargetFileContents {
    pub fn download(&self) -> Option<&Download> {
        match self {
            Self::Download { download, .. } => Some(download),
            Self::Cached { download, .. } => download.as_ref(),
        }
    }

    pub fn cached(&self) -> Option<&ObjectFile> {
        match self {
            Self::Download { cached, .. } => cached.as_ref(),
            Self::Cached { file, .. } => Some(file),
        }
    }

    pub fn is_same_file_as(&self, other: &Self) -> bool {
        if let (Some(ours), Some(theirs)) = (self.cached(), other.cached()) {
            return ours.object.key == theirs.object.key;
        }

        match (self.download(), other.download()) {
            (Some(ours), Some(theirs)) => ours.is_same_file_as(theirs),
            _ => false,
        }
    }
}
