mod keys;
mod rows;

use mcman_edit::{Edit, Entry, EntryId, FieldKind};
use tui_input::Input;

pub(crate) use rows::AddonRow;

use crate::app::{App, Page};

pub struct Typing {
    pub field: &'static str,
    pub kind: FieldKind,
    pub input: Input,
}

pub struct AddonPage {
    pub id: EntryId,
    pub selected: usize,
    pub typing: Option<Typing>,
}

impl App {
    pub(crate) fn open_addon(&mut self, id: EntryId) {
        self.open_page(Page::Addon(AddonPage {
            id,
            selected: 0,
            typing: None,
        }));
    }

    pub(crate) fn addon_page(&self) -> Option<&AddonPage> {
        match self.page() {
            Page::Addon(page) => Some(page),
            _ => None,
        }
    }

    pub(crate) fn addon_page_mut(&mut self) -> Option<&mut AddonPage> {
        match self.page_mut()? {
            Page::Addon(page) => Some(page),
            _ => None,
        }
    }

    pub(crate) fn addon_shown(&self) -> Option<Entry> {
        Entry::find(&self.entries, &self.addon_page()?.id)
    }

    pub(crate) fn remove_addon(&mut self) {
        let Some(entry) = self.addon_shown().filter(|entry| entry.actions.remove) else {
            return;
        };
        self.back();
        self.edit(Edit::Remove { id: entry.id });
    }
}
