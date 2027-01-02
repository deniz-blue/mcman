use mcman_io::relative_path::RelativePath;
use mcman_kdl::{EntryDescription, ValueKind};
use url::Url;

const COMMIT_LENGTH: usize = 40;
const SHORT_COMMIT_LENGTH: usize = 7;

const URL: EntryDescription =
    EntryDescription::new("repository url", ValueKind::Url, "Git repository URL");
pub(super) const REV: EntryDescription =
    EntryDescription::new("rev", ValueKind::Text, "Branch, tag or commit")
        .with_default("Default branch");
const PATH: EntryDescription = EntryDescription::new(
    "path",
    ValueKind::Text,
    "Folder or file of the repository to take",
)
.with_default("The whole repository");

addon_source! {
    #[derive(Default)]
    GitAddon("git", "Clone git repository") {
        url: String = required_argument(URL),
        rev: Option<String> = property(REV),
        #[serde(default, skip_serializing_if = "RelativePath::is_root")]
        path: RelativePath = default_property(PATH),
    }
}

pub fn abbreviated_commit(rev: &str) -> &str {
    let is_commit = rev.len() == COMMIT_LENGTH && rev.bytes().all(|byte| byte.is_ascii_hexdigit());

    if is_commit {
        &rev[..SHORT_COMMIT_LENGTH]
    } else {
        rev
    }
}

impl GitAddon {
    pub fn repository_name(&self) -> &str {
        let trimmed = self.url.trim_end_matches('/');
        let last = trimmed.rsplit(['/', ':']).next().unwrap_or(trimmed);

        last.strip_suffix(".git").unwrap_or(last)
    }

    pub fn page(&self) -> Option<Url> {
        Url::parse(&self.url)
            .ok()
            .filter(|url| matches!(url.scheme(), "http" | "https"))
    }
}
