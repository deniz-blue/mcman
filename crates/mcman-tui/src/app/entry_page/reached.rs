use std::collections::HashMap;

use mcman_edit::{Entry, EntryId, Item};
use mcman_model::manifest::Line;

pub(crate) fn entries_by_id(entries: &[Entry]) -> HashMap<&EntryId, &Entry> {
    Entry::walk(entries)
        .map(|entry| (&entry.id, entry))
        .collect()
}

fn counted(count: usize, noun: &str) -> String {
    match count {
        1 => format!("1 {noun}"),
        _ => format!("{count} {noun}s"),
    }
}

pub(crate) fn summary_of_what_it_gets(entries: &[Entry], reached: &[EntryId]) -> String {
    let entries = entries_by_id(entries);
    let includes = reached
        .iter()
        .filter_map(|id| entries.get(id))
        .filter(|entry| matches!(entry.item, Item::Line(Line::Include(_))))
        .count();
    let addons = counted(reached.len() - includes, "addon");

    match includes {
        0 => addons,
        _ => format!("{addons}, {}", counted(includes, "include")),
    }
}
