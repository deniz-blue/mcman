use std::{collections::HashMap, rc::Rc};

use mcman_edit::{Entry, EntryId, EntryKind};

use crate::app::App;

pub(crate) fn entries_by_id(entries: &[Entry]) -> HashMap<&EntryId, &Entry> {
    fn collect<'a>(entries: &'a [Entry], found: &mut HashMap<&'a EntryId, &'a Entry>) {
        for entry in entries {
            found.insert(&entry.id, entry);
            collect(&entry.children, found);
        }
    }
    let mut found = HashMap::new();
    collect(entries, &mut found);

    found
}

fn counted(count: usize, noun: &str) -> String {
    match count {
        1 => format!("1 {noun}"),
        _ => format!("{count} {noun}s"),
    }
}

impl App {
    pub(crate) fn reached_by_target(&self, target: &EntryId) -> Rc<[EntryId]> {
        self.reached_by_targets
            .borrow_mut()
            .entry(target.clone())
            .or_insert_with(|| self.document.entries_in_target(target).into())
            .clone()
    }

    pub(crate) fn summary_of_what_it_gets(&self, reached: &[EntryId]) -> String {
        let entries = entries_by_id(&self.entries);
        let includes = reached
            .iter()
            .filter_map(|id| entries.get(id))
            .filter(|entry| entry.kind == EntryKind::Include)
            .count();
        let addons = counted(reached.len() - includes, "addon");

        match includes {
            0 => addons,
            _ => format!("{addons}, {}", counted(includes, "include")),
        }
    }
}
