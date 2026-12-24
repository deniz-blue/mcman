mod inside;
mod keys;
mod rows;

use mcman_edit::{Entry, EntryId, EntryKind, Field, FieldKind};
use mcman_ops::editing::key_of;
use tui_input::Input;

pub(crate) use inside::contents_summary;
pub(crate) use keys::OVERWRITE_PROPERTY;
pub(crate) use rows::PageRow;

use crate::{
    app::{App, Draft, Lookup, Page},
    worker::Command,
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
    pub draft: Option<Draft>,
}

fn name_field(entry: &Entry) -> Option<&Field> {
    if entry.addon_kind().is_some() || entry.kind == EntryKind::Addon {
        return None;
    }
    let argument = entry
        .fields
        .iter()
        .find(|field| field.is_argument && field.kind == FieldKind::Text);

    argument.or_else(|| entry.fields.iter().find(|field| field.name == "name"))
}

impl App {
    pub(crate) fn open_entry(&mut self, id: EntryId) {
        self.open_page(Page::Entry(EntryPage {
            id,
            selected: 0,
            typing: None,
            draft: None,
        }));
        let selected = self.row_selected_on_opening();
        if let Some(page) = self.entry_page_mut() {
            page.selected = selected;
        }
        self.describe_opened();
    }

    fn describe_opened(&mut self) {
        let Some(entry) = self.entry_on_page() else {
            return;
        };
        if self.description(&entry).is_some() {
            return;
        }
        if let Some(addon) = entry.addon {
            self.lookups.insert(key_of(&addon), Lookup::OfTheOpened);
            self.commands.push(Command::DescribeOpened(Box::new(addon)));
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
        match self.is_the_pack(id) {
            true => Some(self.top.clone()),
            false => Entry::find(&self.entries, id),
        }
    }

    pub(crate) fn entry_on_page(&self) -> Option<Entry> {
        self.entry_by_id(&self.entry_page()?.id)
    }

    pub(crate) fn rename_on_page(&mut self) {
        let Some(entry) = self.entry_on_page() else {
            return;
        };
        let Some(field) = name_field(&entry).cloned() else {
            return;
        };
        let position = self
            .selectable_page_rows()
            .iter()
            .position(|row| matches!(row, PageRow::Field(shown) if shown.name == field.name));
        if let Some(page) = self.entry_page_mut() {
            page.selected = position.unwrap_or_default();
        }
        self.start_typing(field.name, field.kind, field.value);
    }

    pub(crate) fn rename_at_cursor(&mut self) {
        let Some(entry) = self.current().filter(|entry| name_field(entry).is_some()) else {
            return;
        };
        let id = entry.id.clone();
        self.open_entry(id);
        self.rename_on_page();
    }

    pub(crate) fn remove_on_page(&mut self) {
        if self.draft().is_some() {
            return self.back();
        }
        if let Some(PageRow::Minecraft(platform)) = self.selected_page_row() {
            return self.remove_entries(vec![platform.id]);
        }
        let Some(entry) = self.entry_on_page().filter(|entry| entry.actions.remove) else {
            return;
        };
        self.back();
        self.remove_entries(vec![entry.id]);
    }
}
