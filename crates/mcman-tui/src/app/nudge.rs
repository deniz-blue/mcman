use mcman_edit::{Edit, Entry, Place};
use mcman_ops::editing::PackFile;

use crate::{
    app::{confirm::lineage, App},
    rows::is_shown_in_the_title,
    settings::SortOrder,
};

impl App {
    pub(crate) fn nudge(&mut self, is_up: bool) {
        let can_reorder =
            matches!(self.file, PackFile::Manifest(_)) && self.filter.value().is_empty();
        if !can_reorder {
            return;
        }
        if self.settings.sort != SortOrder::File {
            return self.complain("sorted by name: press , for file order");
        }
        let Some(place) = self.place_one_row_away(is_up) else {
            return;
        };
        let Some(id) = self.current().map(|entry| entry.id.clone()) else {
            return;
        };
        if let Some(moved) = self.edit(Edit::Move { id, place }) {
            self.reveal(&moved);
        }
    }

    fn place_one_row_away(&self, is_up: bool) -> Option<Place> {
        let entry = self.current().filter(|entry| entry.actions.relocate)?;
        let above = lineage(&self.entries, &entry.id)?;
        let mut outward = above.iter().rev().skip(1).copied();
        let parent = outward.next();
        let grandparent = outward.next().unwrap_or(&self.top);
        let siblings: Vec<&Entry> = parent
            .map_or(&self.entries, |parent| &parent.children)
            .iter()
            .filter(|sibling| !sibling.kind.is_on_disk())
            .filter(|sibling| parent.is_some() || !is_shown_in_the_title(sibling))
            .collect();
        let at = siblings.iter().position(|sibling| sibling.id == entry.id)?;
        let neighbour = match is_up {
            true => at.checked_sub(1).map(|at| siblings[at]),
            false => siblings.get(at + 1).copied(),
        };
        let takes_it = |holder: &Entry| holder.takes.contains(&entry.node);

        match neighbour {
            Some(next) if self.is_open(next) && takes_it(next) => {
                let first = next.children.iter().find(|child| !child.kind.is_on_disk());

                Some(match first {
                    Some(first) if !is_up => Place::Before(first.id.clone()),
                    _ => Place::Into(next.id.clone()),
                })
            }
            Some(next) if is_up => Some(Place::Before(next.id.clone())),
            Some(next) => Some(Place::After(next.id.clone())),
            None => {
                let parent = parent.filter(|_| takes_it(grandparent))?;

                Some(match is_up {
                    true => Place::Before(parent.id.clone()),
                    false => Place::After(parent.id.clone()),
                })
            }
        }
    }
}
