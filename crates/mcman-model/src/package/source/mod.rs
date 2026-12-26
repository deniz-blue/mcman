use crate::package::{
    archive::Archive,
    folder::PinnedFolder,
    source::{download::Download, git::Git, text::TextInput},
};

pub mod curseforge;
pub mod download;
pub mod git;
pub mod modrinth;
pub mod text;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PinnedInput {
    Download(Download),
    Git(Git),
    Folder(PinnedFolder),
    Archive(Archive),
    Text(TextInput),
}
