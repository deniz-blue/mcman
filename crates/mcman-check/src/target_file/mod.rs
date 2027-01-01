use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{download::DownloadAddon, AddonSource, OptionalInstall},
    lockfile::File,
    manifest::{EntryNodeKind, TargetType},
    target::{ResolvedTarget, TargetEntry},
};
use mcman_types::Side;
use miette::{bail, miette, Result};
use url::Url;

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
        target: &ResolvedTarget,
        cached: &CachedPackages,
    ) -> Result<Vec<Self>> {
        let per_entry = target
            .entries_on(kind.side())
            .map(|entry| Self::of_entry(entry, cached))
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
            download: self.contents.download()?.clone(),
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

    fn of_entry(entry: &TargetEntry, cached: &CachedPackages) -> Result<Vec<Self>> {
        let mut files = Self::as_installed(entry, cached)?;

        if let Some(url) = &entry.meta.download_url {
            let count = files.len();
            let [file] = files.as_mut_slice() else {
                bail!(
                    "`meta:download-url` is the address of one file, but {} has {count}",
                    entry.label
                );
            };
            file.contents
                .download_from(url, entry.resolved.output.first());
        }

        Ok(files)
    }

    fn as_installed(entry: &TargetEntry, cached: &CachedPackages) -> Result<Vec<Self>> {
        let placed = |path: &RelativePath, contents, addon: Option<&AddonSource>| Self {
            addon: addon.cloned(),
            path: entry.directory.join(path),
            side: entry.meta.side(),
            overwrite: entry.meta.overwrite,
            display_name: entry.meta.display_name.clone(),
            metafile: entry.meta.metafile.clone(),
            optional: entry.meta.optional.clone(),
            kind: entry.declared_as.kind(),
            declared_by: entry.label.clone(),
            declaring_directory: entry.directory.clone(),
            contents,
        };

        if let Some(downloads) = entry.downloads_if_only_downloads() {
            return Ok(downloads
                .into_iter()
                .enumerate()
                .map(|(index, download)| {
                    let path = download.path.clone();
                    let contents = TargetFileContents::Download {
                        cached: cached.find_file(entry, &path).cloned(),
                        download,
                    };

                    placed(&path, contents, entry.addon_of_output_file(index))
                })
                .collect());
        }

        Ok(cached
            .files_of(entry)?
            .iter()
            .map(|file| {
                let listed = entry
                    .resolved
                    .output
                    .iter()
                    .find(|listed| listed.path == file.path);
                let contents = TargetFileContents::Cached {
                    file: file.clone(),
                    download: listed.and_then(File::download),
                };

                placed(
                    &file.path,
                    contents,
                    listed.and_then(|it| it.addon.as_ref()),
                )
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

    fn download_from(&mut self, url: &Url, locked: Option<&File>) {
        match self {
            Self::Download { download, .. } => url.as_str().clone_into(&mut download.url),
            Self::Cached { file, download } => {
                *download = Some(DownloadAddon {
                    url: url.to_string(),
                    path: file.path.clone(),
                    checksums: locked.and_then(|locked| locked.checksums.clone()),
                    size: locked.and_then(|locked| locked.size),
                });
            }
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
