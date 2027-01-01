use mcman_model::target::ResolvedTarget;
use mcman_resolve::{file_name::differing_parts, identified::IdentifiedFiles};

use crate::changelog::listed_addon::{escaped, ListedAddon};

pub(super) struct AddonChanges<'a> {
    added: Vec<ListedAddon<'a>>,
    updated: Vec<Update<'a>>,
    removed: Vec<ListedAddon<'a>>,
}

struct Update<'a> {
    before: ListedAddon<'a>,
    after: ListedAddon<'a>,
}

const SIGNS_OF_ONE_ADDON_SUREST_FIRST: [fn(&ListedAddon, &ListedAddon) -> bool; 5] = [
    |old, new| old.is_same_addon_as(new) && old.has_same_version_as(new),
    |old, new| old.is_same_addon_as(new) && old.is_in_the_folder_of(new),
    |old, new| old.is_same_addon_as(new),
    |old, new| old.shares_a_file_with(new),
    |old, new| old.is_in_the_folder_of(new) && old.shares_a_name_with(new),
];

impl<'a> AddonChanges<'a> {
    pub fn between(
        before: &'a ResolvedTarget,
        after: &'a ResolvedTarget,
        identified: &IdentifiedFiles,
    ) -> Self {
        let mut changes = Self {
            added: ListedAddon::all_in(after, identified),
            updated: Vec::new(),
            removed: ListedAddon::all_in(before, identified),
        };
        for is_same_addon in SIGNS_OF_ONE_ADDON_SUREST_FIRST {
            changes.match_removed_with_added(is_same_addon);
        }
        changes.added.sort_by_key(ListedAddon::sort_key);
        changes.removed.sort_by_key(ListedAddon::sort_key);
        changes
            .updated
            .sort_by_key(|update| update.after.sort_key());

        changes
    }

    fn match_removed_with_added(&mut self, is_same_addon: fn(&ListedAddon, &ListedAddon) -> bool) {
        for before in std::mem::take(&mut self.removed) {
            let mut added = self.added.iter();
            let Some(at) = added.position(|after| is_same_addon(&before, after)) else {
                self.removed.push(before);
                continue;
            };
            let after = self.added.remove(at);
            if !before.has_same_version_as(&after) {
                self.updated.push(Update { before, after });
            }
        }
    }

    pub fn sections(&self) -> [(&'static str, Vec<String>); 3] {
        [
            ("Added", self.added.iter().map(ListedAddon::line).collect()),
            ("Updated", self.updated.iter().map(Update::line).collect()),
            (
                "Removed",
                self.removed.iter().map(ListedAddon::line).collect(),
            ),
        ]
    }
}

impl Update<'_> {
    fn line(&self) -> String {
        let title = self.after.linked_title();
        let numbered = match (self.before.version(), self.after.version()) {
            (Some(old), Some(new)) if old != new => Some((old, new)),
            _ => self
                .before
                .file_name()
                .zip(self.after.file_name())
                .and_then(|(old, new)| differing_parts(old, new)),
        };

        match numbered {
            Some((old, new)) => format!("{title} {} to {}", escaped(&old), escaped(&new)),
            None => format!("{title} (new file)"),
        }
    }
}
