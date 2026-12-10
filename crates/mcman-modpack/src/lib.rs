pub mod mrpack;
pub mod packweave;
pub mod packwiz;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackFormat {
    Mrpack,
    Packwiz,
    Packweave,
}
