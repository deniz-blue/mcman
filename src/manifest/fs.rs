use std::path::PathBuf;

use crate::core::{
    kdl::{KdlRead, Reader},
    relative_path::RelativePath,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopyFile {
    pub from: PathBuf,
    pub to: RelativePath,
    pub overwrite: bool,
}

impl KdlRead for CopyFile {
    fn read(reader: &mut Reader) -> Self {
        Self {
            from: reader.required_path_argument("source path"),
            to: reader
                .required_parsed_argument("destination path")
                .unwrap_or_default(),
            overwrite: reader.flag_property("overwrite"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SymlinkFile {
    pub from: PathBuf,
    pub to: RelativePath,
}

impl KdlRead for SymlinkFile {
    fn read(reader: &mut Reader) -> Self {
        Self {
            from: reader.required_path_argument("source path"),
            to: reader
                .required_parsed_argument("destination path")
                .unwrap_or_default(),
        }
    }
}
