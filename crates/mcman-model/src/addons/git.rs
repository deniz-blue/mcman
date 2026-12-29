use mcman_io::relative_path::RelativePath;
use mcman_kdl::{EntryDescription, ValueKind};

const URL: EntryDescription =
    EntryDescription::new("repository url", ValueKind::Url, "Git repository URL");
const PATH: EntryDescription =
    EntryDescription::new("path", ValueKind::Text, "Output folder").with_default("Current folder");
pub(super) const REV: EntryDescription =
    EntryDescription::new("rev", ValueKind::Text, "Branch, tag or commit")
        .with_default("Default branch");

addon_source! {
    #[derive(Default)]
    GitAddon("git", "Clone git repository") {
        url: String = required_argument(URL) => same,
        path: RelativePath = default_property(PATH) => same,
        rev: Option<String> = property(REV) => same,
    }
}
