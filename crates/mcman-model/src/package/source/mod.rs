use crate::package::{
    archive::Archive,
    folder::PinnedFolder,
    source::{download::Download, git::Git},
};

pub mod curseforge;
pub mod download;
pub mod git;
pub mod modrinth;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PinnedInput {
    Download(Download),
    Git(Git),
    Folder(PinnedFolder),
    Archive(Archive),
}
