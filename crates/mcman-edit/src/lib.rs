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
mod placing;
mod replay;

pub use document::{FileRewrite, PackDocument, PackHeader};
pub use edit::{Addition, Edit, EditError, InsertionPoint, ProjectVersion, VersionChange};
pub use entry::{
    addon_name, entry_name, Actions, AddonItem, Entry, EntryField, EntryId, FieldKind, Item,
    ListedIn, Listing, OnDisk,
};
pub use files::FileContents;
pub use mcman_kdl::AllowedValue;
use mcman_kdl::DecodeError;

pub fn introduced_problems(
    before: Vec<DecodeError>,
    mut after: Vec<DecodeError>,
) -> Vec<DecodeError> {
    let mut known = before;
    after.retain(|problem| {
        let same = known.iter().position(|old| old.message == problem.message);
        match same {
            Some(position) => {
                known.swap_remove(position);
                false
            }
            None => true,
        }
    });

    after
}
