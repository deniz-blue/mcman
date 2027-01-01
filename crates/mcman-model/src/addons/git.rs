use kdl::KdlNode;
use mcman_io::relative_path::RelativePath;
use mcman_kdl::{
    push_property, EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind,
};
use serde::{Deserialize, Serialize};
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

#[serde_with::skip_serializing_none]
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GitAddon {
    pub url: String,
    pub rev: Option<String>,
    #[serde(default, skip_serializing_if = "RelativePath::is_root")]
    pub path: RelativePath,
}

impl KdlVariant for GitAddon {
    const TYPE_NAME: &'static str = "git";
    const MEANING: &'static str = "Clone git repository";
}

impl KdlRead for GitAddon {
    fn read(reader: &mut Reader) -> Self {
        Self {
            url: reader.required_argument(&URL),
            rev: reader.property(&REV),
            path: reader.parsed_property(&PATH).unwrap_or_default(),
        }
    }
}

impl KdlWrite for GitAddon {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.url.as_str());
        push_property(node, &REV, self.rev.as_deref());
        let path = (!self.path.is_root()).then(|| self.path.to_string());
        push_property(node, &PATH, path);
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
