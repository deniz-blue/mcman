mod inside;
mod keys;
mod reached;
mod rows;

use mcman_edit::{Entry, EntryField, EntryId, FieldKind};
use mcman_editing::describe::DescriptionKey;
use tui_input::Input;

pub(crate) use inside::contents_summary;
pub(crate) use keys::OVERWRITE_PROPERTY;
pub(crate) use reached::entries_by_id;
pub(crate) use rows::{version_is_picked_from_a_list, PageRow};

use crate::{
    app::{App, Lookup, Page},
    worker::WorkerRequest,
};

pub struct Typing {
    pub field: String,
    pub kind: FieldKind,
    pub input: Input,
}

pub struct EntryPage {
    pub id: EntryId,
    pub selected: usize,
    pub typing: Option<Typing>,
    pub scroll: u16,
}

impl App {
    pub(crate) fn name_field(&self, entry: &Entry) -> Option<EntryField> {
        if entry.is_an_addon() {
            return None;
        }
        let mut fields = self.document.fields(&entry.id);
        let argument = fields
            .iter()
            .position(|field| field.is_argument && field.kind == FieldKind::Text);
        let position = argument.or_else(|| fields.iter().position(|field| field.name == "name"))?;

        Some(fields.swap_remove(position))
    }

    pub(crate) fn open_entry(&mut self, id: EntryId) {
        self.open_page(Page::Entry(EntryPage {
            id,
            selected: 0,
            typing: None,
            scroll: 0,
        }));
        self.describe_opened();
    }

    fn describe_opened(&mut self) {
        let Some(entry) = self.entry_on_page() else {
            return;
        };
        if self.description(&entry).is_some() {
            return;
        }
        if let Some(addon) = entry.addon().cloned() {
            self.lookups
                .insert(DescriptionKey::of(&addon), Lookup::OfTheOpened);
            self.commands
                .push(WorkerRequest::DescribeOpened(Box::new(addon)));
        }
    }

    pub(crate) fn entry_page(&self) -> Option<&EntryPage> {
        match self.page() {
            Page::Entry(page) => Some(page),
            _ => None,
        }
    }

    pub(crate) fn entry_page_mut(&mut self) -> Option<&mut EntryPage> {
        match self.page_mut()? {
            Page::Entry(page) => Some(page),
            _ => None,
        }
    }

    pub(crate) fn entry_by_id(&self, id: &EntryId) -> Option<Entry> {
        if self.is_the_pack(id) {
            Some(self.top.clone())
        } else {
            Entry::find(&self.entries, id).cloned()
        }
    }

    pub(crate) fn entry_on_page(&self) -> Option<Entry> {
        self.entry_by_id(&self.entry_page()?.id)
    }

    pub(crate) fn rename_on_page(&mut self) {
        let Some(entry) = self.entry_on_page() else {
            return;
        };
        let Some(field) = self.name_field(&entry) else {
            return;
        };
        self.select_page_row(
            |row| matches!(row, PageRow::Field(shown) if shown.name == field.name),
        );
        self.start_typing(field.name, field.kind, field.value);
    }

    pub(crate) fn select_page_row(&mut self, is_wanted: impl Fn(&PageRow) -> bool) {
        let position = self.selectable_page_rows().iter().position(is_wanted);
        if let (Some(position), Some(page)) = (position, self.entry_page_mut()) {
            page.selected = position;
        }
    }

    pub(crate) fn rename_at_cursor(&mut self) {
        let is_named = |entry: &&Entry| self.name_field(entry).is_some();
        let Some(entry) = self.current().filter(is_named) else {
            return;
        };
        let id = entry.id.clone();
        self.open_entry(id);
        self.rename_on_page();
    }

    pub(crate) fn remove_on_page(&mut self) {
        let Some(entry) = self
            .entry_on_page()
            .filter(|entry| self.document.actions(entry).remove)
        else {
            return;
        };
        self.back();
        self.remove_entries(vec![entry.id]);
    }
}
