use std::collections::HashSet;

use mcman_edit::{Entry, EntryId};

pub struct Row<'a> {
    pub entry: &'a Entry,
    pub depth: usize,
    pub parent: Option<&'a EntryId>,
}

pub fn visible<'a>(
    entries: &'a [Entry],
    folded: &HashSet<EntryId>,
    matches: &dyn Fn(&Entry) -> bool,
    filtering: bool,
) -> Vec<Row<'a>> {
    let mut rows = Vec::new();
    walk(entries, None, 0, folded, matches, filtering, &mut rows);

    rows
}

fn walk<'a>(
    entries: &'a [Entry],
    parent: Option<&'a EntryId>,
    depth: usize,
    folded: &HashSet<EntryId>,
    matches: &dyn Fn(&Entry) -> bool,
    filtering: bool,
    rows: &mut Vec<Row<'a>>,
) {
    for entry in entries {
        let start = rows.len();
        rows.push(Row {
            entry,
            depth,
            parent,
        });
        let open = filtering || !folded.contains(&entry.id);

        if open {
            walk(
                &entry.children,
                Some(&entry.id),
                depth + 1,
                folded,
                matches,
                filtering,
                rows,
            );
        }
        if filtering && rows.len() == start + 1 && !matches(entry) {
            rows.pop();
        }
    }
}

/// Folders that only hold plain files start closed.
pub fn folded_at_first(entries: &[Entry], folded: &mut HashSet<EntryId>) {
    for entry in entries {
        if entry.kind.holds_entries() && !entry.children.is_empty() && only_files(entry) {
            folded.insert(entry.id.clone());
        }
        folded_at_first(&entry.children, folded);
    }
}

fn only_files(entry: &Entry) -> bool {
    entry.children.iter().all(|child| {
        child.kind == mcman_edit::EntryKind::File
            || child.source == "file"
            || child.source == "folder"
            || (child.kind.holds_entries() && only_files(child))
    })
}
