use mcman_io::relative_path::RelativePath;
use serde::Serialize;

pub struct TextFile {
    pub path: RelativePath,
    pub text: String,
}

impl TextFile {
    pub(crate) fn json(path: RelativePath, value: &impl Serialize) -> serde_json::Result<Self> {
        let mut text = serde_json::to_string_pretty(value)?;
        text.push('\n');

        Ok(Self { path, text })
    }
}
