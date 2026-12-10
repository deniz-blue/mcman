mod files_by_install_path;
pub mod mrpack;
pub mod packweave;
pub mod packwiz;

pub use files_by_install_path::{ConflictingFiles, Insertion};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackFormat {
    Mrpack,
    Packwiz,
    Packweave,
}
