use std::collections::HashSet;

use mcman_edit::{Entry, EntryId, EntryKind};
use mcman_model::addons::AddonKind;

pub struct Row<'a> {
    pub entry: &'a Entry,
    pub depth: usize,
    pub parent: Option<&'a EntryId>,
    pub copied_at_depth: Option<usize>,
}

pub fn below<'a>(
    top: &'a Entry,
    entries: &'a [Entry],
    folded: &HashSet<EntryId>,
    matches: &dyn Fn(&Entry) -> bool,
    filtering: bool,
) -> Vec<Row<'a>> {
    let mut walk = Walk {
        folded,
        matches,
        filtering,
        rows: vec![Row {
            entry: top,
            depth: 0,
            parent: None,
            copied_at_depth: None,
        }],
    };
    walk.through(entries, Some(&top.id), 0, None);

    walk.rows
}

struct Walk<'a, 'f> {
    folded: &'f HashSet<EntryId>,
    matches: &'f dyn Fn(&Entry) -> bool,
    filtering: bool,
    rows: Vec<Row<'a>>,
}

impl<'a> Walk<'a, '_> {
    fn through(
        &mut self,
        entries: &'a [Entry],
        parent: Option<&'a EntryId>,
        depth: usize,
        copied_at_depth: Option<usize>,
    ) {
        for entry in entries {
            if depth == 0 && is_shown_in_the_title(entry) {
                continue;
            }
            let start = self.rows.len();
            self.rows.push(Row {
                entry,
                depth,
                parent,
                copied_at_depth,
            });
            let open = self.filtering || !self.folded.contains(&entry.id);

            if open {
                let copied = match entry.kind {
                    EntryKind::CopiedFolder => Some(depth),
                    _ => copied_at_depth,
                };
                self.through(&entry.children, Some(&entry.id), depth + 1, copied);
            }
            if self.filtering && self.rows.len() == start + 1 && !(self.matches)(entry) {
                self.rows.pop();
            }
        }
    }
}

pub fn is_shown_in_the_title(entry: &Entry) -> bool {
    entry.kind == EntryKind::Platform && entry.name == "minecraft" && entry.problem.is_none()
}

pub fn folded_at_first(entries: &[Entry], folded: &mut HashSet<EntryId>) {
    for entry in entries {
        let is_copied = entry.kind == EntryKind::CopiedFolder;
        let holds_only_files = !entry.children.is_empty() && only_files(entry);

        if is_copied || entry.holds_entries() && holds_only_files {
            folded.insert(entry.id.clone());
        }
        folded_at_first(&entry.children, folded);
    }
}

fn only_files(entry: &Entry) -> bool {
    entry.children.iter().all(|child| {
        child.kind == EntryKind::File
            || child.kind == EntryKind::CopiedFolder
            || child.addon_kind() == Some(AddonKind::File)
            || (child.holds_entries() && only_files(child))
    })
}
