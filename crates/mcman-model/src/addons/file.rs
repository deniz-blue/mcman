use std::path::{Path, PathBuf};

use kdl::KdlNode;
use mcman_io::relative_path::RelativePath;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, PathKind, Reader, ValueKind};
use url::Url;

const SOURCE: EntryDescription = EntryDescription::new(
    "source path",
    ValueKind::Path(PathKind::File),
    "pick your file, next to mcman.kdl",
);
const PATH: EntryDescription =
    EntryDescription::new("path", ValueKind::Text, "save it under another name")
        .with_default("the same name");
const WEB_URL: EntryDescription = EntryDescription::new(
    "url",
    ValueKind::Url,
    "have packwiz, packweave and unsup packs link to this address instead of carrying the file",
)
.with_default("the file goes in the pack");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileAddon {
    pub from: PathBuf,
    pub path: RelativePath,
    pub url: Option<Url>,
}

impl KdlVariant for FileAddon {
    const TYPE_NAME: &'static str = "file";
    const MEANING: &'static str = "adds one of your files";
}

impl KdlRead for FileAddon {
    fn read(reader: &mut Reader) -> Self {
        let from: PathBuf = path_clean::clean(reader.required_argument(&SOURCE));
        let path = reader
            .parsed_property(&PATH)
            .or_else(|| file_name_of(&from));

        if path.is_none() {
            reader.reject("`file` needs a `path` when its source has no file name".to_owned());
        }

        Self {
            from,
            path: path.unwrap_or_default(),
            url: read_web_url(reader),
        }
    }
}

impl KdlWrite for FileAddon {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.from.to_string_lossy().as_ref());
        if file_name_of(&self.from).as_ref() != Some(&self.path) {
            node.push((PATH.name, self.path.to_string()));
        }
        if let Some(url) = &self.url {
            node.push((WEB_URL.name, url.as_str()));
        }
    }
}

fn file_name_of(from: &Path) -> Option<RelativePath> {
    RelativePath::parse(from.file_name()?.to_str()?).ok()
}

fn read_web_url(reader: &mut Reader) -> Option<Url> {
    let text = reader.property(&WEB_URL)?;
    // unsup takes a packwiz metafile's url as absolute and never resolves it against the pack.
    let url = Url::parse(&text)
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https"));

    if url.is_none() {
        reader.reject(format!(
            "`url` must be an absolute http or https URL, not `{text}`"
        ));
    }

    url
}
