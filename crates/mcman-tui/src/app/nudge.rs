use mcman_edit::{Edit, Entry, InsertionPoint};

use crate::{app::App, settings::SortOrder};

impl App {
    fn can_reorder(&self) -> bool {
        self.pack.document.manifest().is_some() && self.tree.filter.value().is_empty()
    }

    pub(crate) fn can_nudge(&self, is_up: bool) -> bool {
        self.can_reorder()
            && self.ui.settings.sort == SortOrder::File
            && self.place_one_row_away(is_up).is_some()
    }

    pub(crate) fn nudge(&mut self, is_up: bool) {
        if !self.can_reorder() {
            return;
        }
        if self.ui.settings.sort != SortOrder::File {
            return self.ui.complain("sorted by name: press , for file order");
        }
        let Some(place) = self.place_one_row_away(is_up) else {
            return;
        };
        let Some(id) = self.tree.current(&self.pack).map(|entry| entry.id.clone()) else {
            return;
        };
        if let Some(moved) = self.edit(&Edit::Move { id, place }) {
            self.tree.reveal(&self.pack, &moved);
        }
    }

    fn place_one_row_away(&self, is_up: bool) -> Option<InsertionPoint> {
        let entry = self
            .tree
            .current(&self.pack)
            .filter(|entry| self.pack.document.actions(entry).relocate)?;
        let above = Entry::lineage(&self.pack.entries, &entry.id)?;
        let mut outward = above.iter().rev().skip(1).copied();
        let parent = outward.next();
        let grandparent = outward.next().unwrap_or(&self.pack.top);
        let siblings: Vec<&Entry> = parent
            .map_or(&self.pack.entries, |parent| &parent.children)
            .iter()
            .filter(|sibling| !sibling.is_on_disk())
            .collect();
        let at = siblings.iter().position(|sibling| sibling.id == entry.id)?;
        let neighbour = if is_up {
            at.checked_sub(1).map(|at| siblings[at])
        } else {
            siblings.get(at + 1).copied()
        };
        let takes_it = |holder: &Entry| {
            self.pack
                .document
                .takes(holder)
                .contains(&entry.node_name())
        };

        match neighbour {
            Some(next) if self.tree.is_open(next) && takes_it(next) => {
                let first = next.children.iter().find(|child| !child.is_on_disk());

                Some(match first {
                    Some(first) if !is_up => InsertionPoint::Before(first.id.clone()),
                    _ => InsertionPoint::Into(next.id.clone()),
                })
            }
            Some(next) if is_up => Some(InsertionPoint::Before(next.id.clone())),
            Some(next) => Some(InsertionPoint::After(next.id.clone())),
            None => {
                let parent = parent.filter(|_| takes_it(grandparent))?;

                Some(if is_up {
                    InsertionPoint::Before(parent.id.clone())
                } else {
                    InsertionPoint::After(parent.id.clone())
                })
            }
        }
    }
}
