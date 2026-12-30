use std::collections::HashSet;

use mcman_io::relative_path::{RelativePath, RelativePathError};
use mcman_kdl::Spanned;
use mcman_model::{
    addons::{file::FileAddon, folder::FolderAddon, AddonSource},
    manifest::Directory,
};
use mcman_types::Side;

use crate::project::placed::PlacedAddon;
use mcman_resolve::package_cache::object_file::ObjectFile;

pub(crate) const LOOSE_FILES_FOLDERS: [&str; 3] = [
    loose_files_folder(Side::Both),
    loose_files_folder(Side::Client),
    loose_files_folder(Side::Server),
];

pub(crate) const fn loose_files_folder(side: Side) -> &'static str {
    match side {
        Side::Both => "files",
        Side::Client => "client-files",
        Side::Server => "server-files",
    }
}

pub(crate) struct LooseFile {
    pub side: Side,
    pub file: ObjectFile,
}

impl LooseFile {
    pub fn in_project(&self) -> Result<ObjectFile, RelativePathError> {
        let folder = RelativePath::parse(loose_files_folder(self.side))?;

        Ok(self.file.in_directory(&folder))
    }
}

pub(crate) fn directories_using(
    files: &[LooseFile],
) -> Result<Vec<Spanned<Directory>>, RelativePathError> {
    let mut used_folders = HashSet::new();
    let mut directories = Vec::new();

    for loose in files {
        let in_project = loose_files_folder(loose.side);
        let path = loose.file.path.to_string();
        let (directory, source) = if let Some((folder, _)) = path.split_once('/') {
            if !used_folders.insert((in_project, folder.to_owned())) {
                continue;
            }
            let source = AddonSource::Folder(FolderAddon {
                from: format!("./{in_project}/{folder}").into(),
            });

            (RelativePath::parse(folder)?, source)
        } else {
            let source = AddonSource::File(FileAddon {
                from: format!("./{in_project}/{path}").into(),
                path: loose.file.path.clone(),
                url: None,
            });

            (RelativePath::root(), source)
        };
        let placed = PlacedAddon::new(directory, loose.side, source);
        directories.push(Spanned::from(Directory {
            path: placed.directory,
            addons: vec![placed.addon.into()],
            ..Directory::default()
        }));
    }

    Ok(directories)
}
