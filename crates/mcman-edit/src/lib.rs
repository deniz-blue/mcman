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

pub use document::{
    DocumentKind, FileRewrite, LineProblem, PackDocument, PackHeader, TargetSummary,
};
pub use edit::{Edit, EditError, FieldValue, InsertionPoint, NewAddon, ReleaseFile};
pub use entry::{
    entry_name, Actions, AddonRow, Entry, EntryField, EntryId, FieldKind, FileRow, Folder,
    ListedIn, Listing, OnDisk, Row, Setting, Version,
};
pub use files::FileContents;
pub use mcman_kdl::AllowedValue;

pub fn introduced_problems(
    before: Vec<LineProblem>,
    mut after: Vec<LineProblem>,
) -> Vec<LineProblem> {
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
