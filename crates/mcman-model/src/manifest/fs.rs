use std::path::PathBuf;

use mcman_io::{fs::normalize_path, relative_path::RelativePath};
use mcman_kdl::{KdlNamedNode, KdlRead, Reader};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopyFile {
    pub from: PathBuf,
    pub to: RelativePath,
    pub overwrite: bool,
}

impl KdlNamedNode for CopyFile {
    const NODE_NAME: &'static str = "fs:copy";
}

impl KdlRead for CopyFile {
    fn read(reader: &mut Reader) -> Self {
        Self {
            from: normalize_path(reader.required_argument("source path")),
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

impl KdlNamedNode for SymlinkFile {
    const NODE_NAME: &'static str = "fs:symlink";
}

impl KdlRead for SymlinkFile {
    fn read(reader: &mut Reader) -> Self {
        Self {
            from: normalize_path(reader.required_argument("source path")),
            to: reader
                .required_parsed_argument("destination path")
                .unwrap_or_default(),
        }
    }
}
