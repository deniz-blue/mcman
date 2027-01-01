use kdl::{KdlNode, KdlValue};

use crate::Reader;

#[derive(Default)]
pub(super) struct OldSpelling {
    claimed: Vec<&'static str>,
    reasons: Vec<String>,
    line: Option<KdlNode>,
    folder: Option<String>,
}

impl<'a> Reader<'a, '_> {
    pub fn old_property(&mut self, name: &'static str) -> Option<&'a KdlValue> {
        let entry = self.node.entry(name).filter(|_| !self.old.claims(name))?;
        self.old.claimed.push(name);

        Some(entry.value())
    }

    /// The line as it is written now, for the caller to edit. The node is rejected with it.
    pub fn rewrite_line(&mut self, reason: impl Into<String>) -> &mut KdlNode {
        self.old.reasons.push(reason.into());
        let node = self.node;

        self.old.line.get_or_insert_with(|| {
            let mut line = node.clone();
            line.clear_children();
            line.clear_format();

            line
        })
    }

    pub fn renamed_property(&mut self, old: &'static str, new: &str) {
        if self.old_property(old).is_some() {
            let line = self.rewrite_line(format!("`{old}=` is now `{new}=`"));
            if let Some(entry) = line.entry_mut(old) {
                entry.set_name(Some(new));
            }
        }
    }

    pub fn move_line_into_folder(&mut self, folder: impl Into<String>) {
        self.old.folder = Some(folder.into());
    }
}

impl OldSpelling {
    pub(super) fn claims(&self, name: &str) -> bool {
        self.claimed.contains(&name)
    }

    pub(super) fn rejection(self) -> Option<String> {
        let line = self.line?.to_string();
        let mut line = line.trim().to_owned();
        if let Some(folder) = self.folder {
            line = format!("dir {} {{ {line} }}", KdlValue::from(folder));
        }

        Some(format!("{}, write:\n  {line}", self.reasons.join(" and ")))
    }
}
