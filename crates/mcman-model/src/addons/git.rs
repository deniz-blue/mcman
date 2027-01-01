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

#[serde_with::skip_serializing_none]
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GitAddon {
    pub url: String,
    pub rev: Option<String>,
}

impl KdlVariant for GitAddon {
    const TYPE_NAME: &'static str = "git";
    const MEANING: &'static str = "Clone git repository";
}

impl KdlRead for GitAddon {
    fn read(reader: &mut Reader) -> Self {
        let url = reader.required_argument(&URL);
        move_path_into_folder(reader);

        Self {
            url,
            rev: reader.property(&REV),
        }
    }
}

impl KdlWrite for GitAddon {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.url.as_str());
        push_property(node, &REV, self.rev.as_deref());
    }
}

fn move_path_into_folder(reader: &mut Reader) {
    let Some(written) = reader
        .old_property("path")
        .and_then(|value| value.as_string())
    else {
        return;
    };
    reader
        .rewrite_line("`use git` takes no `path=`, its folder is the `dir` it is in")
        .remove("path");
    if RelativePath::parse(written).map_or(true, |folder| !folder.is_root()) {
        reader.move_line_into_folder(written);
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
