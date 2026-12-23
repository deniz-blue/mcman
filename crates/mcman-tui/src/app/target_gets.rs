use mcman_edit::{Entry, EntryId, EntryKind};

use crate::app::{confirm::lineage, App, Page};

pub struct TargetGets {
    pub target: EntryId,
    pub selected: usize,
}

impl App {
    pub(crate) fn entries_in_target(&self, target: &EntryId) -> Vec<Entry> {
        self.document
            .entries_in_target(target)
            .iter()
            .filter_map(|id| Entry::find(&self.entries, id))
            .collect()
    }

    pub(crate) fn summary_of_what_it_gets(&self, target: &EntryId) -> String {
        let reached = self.entries_in_target(target);
        let includes = reached
            .iter()
            .filter(|entry| entry.kind == EntryKind::Include)
            .count();
        let plural = |count: usize, noun: &str| match count {
            1 => format!("1 {noun}"),
            _ => format!("{count} {noun}s"),
        };
        let addons = plural(reached.len() - includes, "addon");

        match includes {
            0 => addons,
            _ => format!("{addons}, {}", plural(includes, "include")),
        }
    }

    pub(crate) fn where_from(&self, id: &EntryId) -> String {
        let above = lineage(&self.entries, id).unwrap_or_default();
        let holders: Vec<String> = above
            .iter()
            .take(above.len().saturating_sub(1))
            .map(|holder| match holder.kind {
                EntryKind::Directory => format!("{}/", holder.name),
                _ => holder.name.clone(),
            })
            .collect();

        match holders.is_empty() {
            true => self.top.name.clone(),
            false => holders.join(" › "),
        }
    }

    pub(crate) fn shown_target_gets(&self) -> Option<(EntryId, usize)> {
        match self.page() {
            Page::Gets(page) => Some((page.target.clone(), page.selected)),
            _ => None,
        }
    }

    pub(crate) fn open_target_gets(&mut self, target: EntryId) {
        self.open_page(Page::Gets(TargetGets {
            target,
            selected: 0,
        }));
    }

    pub(crate) fn open_what_a_target_gets(&mut self) {
        let Some((target, selected)) = self.shown_target_gets() else {
            return;
        };
        let chosen = self.entries_in_target(&target).into_iter().nth(selected);

        if let Some(entry) = chosen {
            self.open_entry(entry.id);
        }
    }
}
