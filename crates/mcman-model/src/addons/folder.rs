use std::path::PathBuf;

use mcman_kdl::{EntryDescription, PathKind, ValueKind};

const SOURCE: EntryDescription = EntryDescription::new(
    "source path",
    ValueKind::Path(PathKind::Folder),
    "Folder path relative to the manifest",
);

addon_source! {
    FolderAddon("folder", "Use files from a local folder") {
        from: PathBuf = required_path(SOURCE),
    }
}
