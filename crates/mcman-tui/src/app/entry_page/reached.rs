use std::{collections::HashMap, rc::Rc};

use mcman_edit::{Entry, EntryId, Item};
use mcman_model::manifest::Line;

use crate::app::pack::KnownPack;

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

impl KnownPack {
    pub(crate) fn reached_by_target(&self, target: &EntryId) -> Rc<[EntryId]> {
        self.reached_by_targets
            .borrow_mut()
            .entry(target.clone())
            .or_insert_with(|| {
                let manifest = self.document.manifest();

                manifest
                    .map(|manifest| manifest.entries_in_target(target))
                    .unwrap_or_default()
                    .into()
            })
            .clone()
    }

    pub(crate) fn summary_of_what_it_gets(&self, reached: &[EntryId]) -> String {
        let entries = entries_by_id(&self.entries);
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
}
