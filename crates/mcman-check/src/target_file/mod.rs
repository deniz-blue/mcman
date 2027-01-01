use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{download::DownloadAddon, AddonSource, OptionalInstall},
    lockfile::{LockedTarget, PackageEntry},
    manifest::{EntryNodeKind, TargetType},
};
use mcman_types::Side;
use miette::{miette, Result};

use mcman_resolve::{
    identified::{AddonDownload, IdentifiedFile},
    package_cache::{object_file::ObjectFile, CachedPackages},
};

pub mod merge;

#[derive(Debug)]
pub struct TargetFile {
    pub path: RelativePath,
    pub addon: Option<AddonSource>,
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
        download: DownloadAddon,
        cached: Option<ObjectFile>,
    },
    Cached {
        file: ObjectFile,
        download: Option<DownloadAddon>,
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

    pub fn metafile_name<'a>(&'a self, identified: Option<&'a IdentifiedFile>) -> &'a str {
        let slug = || match identified {
            Some(IdentifiedFile::Modrinth { project, .. }) => Some(project.slug.as_str()),
            Some(IdentifiedFile::CurseForge { .. }) => None,
            None => {
                if let Some(AddonSource::Modrinth(addon)) = &self.addon {
                    Some(addon.id.as_str())
                } else {
                    None
                }
            }
        };

        self.metafile
            .as_deref()
            .or_else(slug)
            .or_else(|| self.path.file_stem())
            .unwrap_or_default()
    }

    pub fn addon_download(&self) -> Option<AddonDownload<'_>> {
        Some(AddonDownload {
            addon: self.addon.as_ref()?,
            download: self.contents.download()?,
        })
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
        let placed = |path: &RelativePath, contents, addon: Option<&AddonSource>| Self {
            addon: addon.cloned(),
            path: entry.directory.join(path),
            side: entry.package.meta.side(),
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
                .enumerate()
                .map(|(index, download)| {
                    let contents = TargetFileContents::Download {
                        download: download.clone(),
                        cached: cached.find_file(entry, &download.path).cloned(),
                    };
                    let main_file = entry.addon.filter(|_| index == 0);

                    placed(&download.path, contents, main_file)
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
                placed(&file.path, contents, None)
            })
            .collect())
    }
}

impl TargetFileContents {
    pub fn download(&self) -> Option<&DownloadAddon> {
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
