use kdl::KdlNode;
use mcman_kdl::{Errors, KdlRead, Reader};

use crate::{
    addons::download::DownloadAddon,
    package::{
        archive::Archive,
        folder::PinnedFolder,
        source::{git::Git, profile::FabricProfile, text::TextInput},
    },
};

pub mod git;
pub mod profile;
pub mod text;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PinnedInput {
    Download(DownloadAddon),
    Git(Git),
    Folder(PinnedFolder),
    Archive(Archive),
    Text(TextInput),
    Profile(FabricProfile),
}

impl PinnedInput {
    pub(crate) fn read_download(node: &KdlNode, errors: &mut Errors) -> Self {
        let mut reader = Reader::new(node, errors);
        let download = DownloadAddon::read(&mut reader);
        if download.checksums.is_none() {
            reader.reject("a locked `download` needs a checksum".to_owned());
        }

        Self::Download(download)
    }
}
