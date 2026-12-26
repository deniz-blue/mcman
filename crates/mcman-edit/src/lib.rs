mod directories;
mod document;
mod edit;
mod entry;
mod files;
mod header;
pub mod instance;
pub mod kdl;
mod line_endings;
pub mod modpack;
pub mod packwiz;
mod replay;

pub use document::{FileChange, ModrinthFile, PackDocument, PackHeader, TargetName};
pub use edit::{Edit, EditError, FieldValue, Listing, NewAddon, PinnedDownload, Place, Release};
pub use entry::{
    entry_name, Actions, Entry, EntryId, EntryKind, EntrySource, Field, FieldKind, ModrinthRef,
    OnDisk, Setting,
};
pub use files::FileContents;
pub use mcman_kdl::Choice;

pub fn introduced_problems(before: Vec<String>, mut after: Vec<String>) -> Vec<String> {
    let mut known = before;
    after.retain(
        |message| match known.iter().position(|old| old == message) {
            Some(position) => {
                known.swap_remove(position);
                false
            }
            None => true,
        },
    );

    after
}
