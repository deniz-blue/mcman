pub mod curseforge;
mod files_by_install_path;
pub mod mrpack;
pub mod packweave;
pub mod packwiz;
pub mod unsup;

pub use files_by_install_path::{ConflictingFiles, Insertion};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackFormat {
    Mrpack,
    Packwiz,
    Packweave,
    CurseForge,
}
