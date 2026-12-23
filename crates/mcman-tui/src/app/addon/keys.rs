use mcman_edit::{Edit, Entry, FieldKind, FieldValue};
use mcman_ops::editing::has_project_page;
use mcman_types::Side;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};
use tui_input::{backend::crossterm::EventHandler, Input};

use crate::app::{
    addon::{AddonRow, Typing},
    disk_path,
    keys::moved,
    project_of, App, Page,
};

fn next_side(side: Side) -> Side {
    match side {
        Side::Client => Side::Server,
        Side::Server => Side::Both,
        Side::Both => Side::Client,
    }
}

impl App {
    pub(crate) fn on_addon_key(&mut self, key: KeyEvent) {
        if self.addon_page().is_some_and(|page| page.typing.is_some()) {
            return self.on_typing_key(key);
        }
        match key.code {
            KeyCode::Esc | KeyCode::Backspace | KeyCode::Left | KeyCode::Char('h') => self.back(),
            KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') => self.act_on_addon_row(),
            KeyCode::Char('d') | KeyCode::Delete => self.remove_addon(),
            KeyCode::Char('s') => self.cycle_side(),
            KeyCode::Char('m') => self.choose_new_folder(),
            KeyCode::Char('u') => self.update_addon(),
            KeyCode::Char('e') => self.edit_file(),
            KeyCode::Char('?') => self.open_page(Page::Help { scroll: 0 }),
            code => {
                let count = self.selectable_addon_rows().len();
                let page_rows = self.page_rows;
                if let Some(page) = self.addon_page_mut() {
                    page.selected = moved(page.selected, code, count, page_rows);
                }
            }
        }
    }

    pub(crate) fn act_on_addon_row(&mut self) {
        let Some(entry) = self.addon_shown() else {
            return;
        };
        let selected = self.addon_page().map_or(0, |page| page.selected);
        let Some(row) = self.selectable_addon_rows().into_iter().nth(selected) else {
            return;
        };
        match row {
            AddonRow::Problem(_) => {}
            AddonRow::From(_) => self.open_preview(&entry),
            AddonRow::Version(field) => self.open_version(&entry, field),
            AddonRow::Side => self.cycle_side(),
            AddonRow::Folder => self.choose_new_folder(),
            AddonRow::Field(field) => match field.kind {
                FieldKind::YesOrNo => {
                    let yes = field.value.as_deref() == Some("yes");
                    let value = Some(FieldValue::YesOrNo(!yes));
                    self.set_field(&entry, field.name, value);
                }
                kind => self.start_typing(field.name, kind, field.value),
            },
            AddonRow::Overwrite => self.toggle_overwrite(&entry),
            AddonRow::NeededBy(id, _) => self.open_addon(id),
            AddonRow::Site(_) => {
                self.open_project_of_entry(&entry);
            }
            AddonRow::Remove => self.remove_addon(),
        }
    }

    fn open_preview(&mut self, entry: &Entry) {
        if let Some(path) = disk_path(entry) {
            self.preview(entry.id.clone(), path);
        }
    }

    fn open_version(&mut self, entry: &Entry, field: &'static str) {
        let has_releases = project_of(entry).is_some_and(|(source, _)| has_project_page(source));
        match has_releases {
            true => self.open_versions_of_entry(entry),
            false => {
                let written = entry.version.clone();
                self.start_typing(field, FieldKind::Text, written);
            }
        }
    }

    fn set_field(&mut self, entry: &Entry, name: &'static str, value: Option<FieldValue>) {
        self.edit(Edit::SetField {
            id: entry.id.clone(),
            name,
            value,
        });
    }

    fn toggle_overwrite(&mut self, entry: &Entry) {
        let unwritten = entry.overwrite.inherited.unwrap_or(true);
        let wanted = !entry.overwrite.own.unwrap_or(unwritten);
        let value = (wanted != unwritten).then_some(FieldValue::YesOrNo(wanted));

        self.set_field(entry, "meta:overwrite", value);
    }

    pub(crate) fn cycle_side(&mut self) {
        let Some(entry) = self.addon_shown().filter(|entry| entry.actions.set_side) else {
            return;
        };
        let choices = self.document.side_choices();
        let unwritten = entry.side.inherited.unwrap_or(Side::Both);
        let next = next_side(entry.side.own.unwrap_or(unwritten));
        let is_unwritten = next == unwritten && choices.contains(&None);
        let side = (!is_unwritten).then_some(next);

        self.edit(Edit::SetSide { id: entry.id, side });
    }

    fn update_addon(&mut self) {
        if let Some(entry) = self.addon_shown() {
            self.update_entries(vec![entry.id]);
        }
    }

    fn start_typing(&mut self, field: &'static str, kind: FieldKind, written: Option<String>) {
        if let Some(page) = self.addon_page_mut() {
            page.typing = Some(Typing {
                field,
                kind,
                input: Input::new(written.unwrap_or_default()),
            });
        }
    }

    fn on_typing_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                if let Some(page) = self.addon_page_mut() {
                    page.typing = None;
                }
            }
            KeyCode::Enter => self.write_typed(),
            _ => {
                if let Some(typing) = self.addon_page_mut().and_then(|page| page.typing.as_mut()) {
                    typing.input.handle_event(&Event::Key(key));
                }
            }
        }
    }

    fn write_typed(&mut self) {
        let Some(entry) = self.addon_shown() else {
            return;
        };
        let Some(typing) = self.addon_page().and_then(|page| page.typing.as_ref()) else {
            return;
        };
        let text = typing.input.value().trim().to_owned();
        let (field, kind) = (typing.field, typing.kind);
        let value = match (text.is_empty(), kind) {
            (true, _) => None,
            (false, FieldKind::Number) => match text.parse() {
                Ok(number) => Some(FieldValue::Number(number)),
                Err(_) => return self.complain(format!("{field} is a number")),
            },
            (false, _) => Some(FieldValue::Text(text)),
        };
        if let Some(page) = self.addon_page_mut() {
            page.typing = None;
        }
        self.set_field(&entry, field, value);
    }
}
