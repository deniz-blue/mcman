use mcman_edit::{Edit, Entry, Field, FieldKind, FieldValue};
use mcman_model::addons::AddonMeta;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};
use tui_input::{backend::crossterm::EventHandler, Input};

use crate::app::{
    disk_path,
    entry_page::{PageRow, Typing},
    keys::moved,
    App, Page, SideOf,
};

pub(crate) const OVERWRITE_PROPERTY: &str = "meta:overwrite";

fn start_of_line(rows: &[PageRow], mut at: usize) -> usize {
    while at > 0 && rows[at].is_a_button() && rows[at - 1].is_a_button() {
        at -= 1;
    }

    at
}

fn end_of_line(rows: &[PageRow], mut at: usize) -> usize {
    while at + 1 < rows.len() && rows[at].is_a_button() && rows[at + 1].is_a_button() {
        at += 1;
    }

    at
}

fn moved_on_page(rows: &[PageRow], selected: usize, code: KeyCode, page: usize) -> usize {
    if selected >= rows.len() {
        return rows.len().saturating_sub(1);
    }

    match code {
        KeyCode::Up | KeyCode::Char('k') => match start_of_line(rows, selected) {
            0 => selected,
            start => start_of_line(rows, start - 1),
        },
        KeyCode::Down | KeyCode::Char('j') => match end_of_line(rows, selected) + 1 {
            below if below < rows.len() => below,
            _ => selected,
        },
        code => moved(selected, code, rows.len(), page),
    }
}

impl App {
    pub(crate) fn on_entry_page_key(&mut self, key: KeyEvent) {
        if self.entry_page().is_some_and(|page| page.typing.is_some()) {
            return self.on_typing_key(key);
        }
        match key.code {
            KeyCode::Esc | KeyCode::Backspace | KeyCode::Tab => self.back(),
            KeyCode::Left | KeyCode::Char('h') => {
                if !self.step_between_buttons(-1) {
                    self.back();
                }
            }
            KeyCode::Right | KeyCode::Char('l') => {
                if !self.step_between_buttons(1) {
                    self.act_on_page_row();
                }
            }
            KeyCode::Enter => self.act_on_page_row(),
            KeyCode::Char('d') | KeyCode::Delete => self.remove_on_page(),
            KeyCode::Char('r') | KeyCode::F(2) => self.rename_on_page(),
            KeyCode::Char('s') => self.choose_side_on_page(),
            KeyCode::Char('m') => self.choose_new_folder(),
            KeyCode::Char('u') => self.update_entry_on_page(),
            KeyCode::Char('w') => self.save_from_anywhere(),
            KeyCode::Char('p') => self.play_the_target(),
            KeyCode::Char('b') => self.build_the_target(),
            KeyCode::Char('?') => self.open_page(Page::Help { scroll: 0 }),
            code => {
                let rows = self.selectable_page_rows();
                let page_rows = self.page_rows;
                if let Some(page) = self.entry_page_mut() {
                    page.selected = moved_on_page(&rows, page.selected, code, page_rows);
                }
            }
        }
    }

    fn step_between_buttons(&mut self, by: isize) -> bool {
        let rows = self.selectable_page_rows();
        let Some(page) = self.entry_page_mut() else {
            return false;
        };
        let is_a_button = |at: usize| rows.get(at).is_some_and(PageRow::is_a_button);
        if !is_a_button(page.selected) {
            return false;
        }
        let beside = page.selected.checked_add_signed(by);
        match beside.filter(|beside| is_a_button(*beside)) {
            Some(beside) => {
                page.selected = beside;
                true
            }
            None => by > 0,
        }
    }

    pub(crate) fn act_on_page_row(&mut self) {
        let Some(entry) = self.entry_on_page() else {
            return;
        };
        let Some(row) = self.selected_page_row() else {
            return;
        };
        match row {
            PageRow::Problem(_) | PageRow::Heading(_) | PageRow::Info(..) => {}
            PageRow::From(_) => self.open_preview(&entry),
            PageRow::Version(field) => self.open_version(&entry, field),
            PageRow::Side => self.choose_side_on_page(),
            PageRow::Move => self.choose_new_folder(),
            PageRow::Field(field) => self.act_on_field(&entry, field),
            PageRow::Overwrite => self.choose_overwrite(&entry),
            PageRow::Listed(id) => self.open_entry(id),
            PageRow::Source { .. } => {
                self.open_project_of_entry(&entry);
            }
            PageRow::Remove => self.remove_on_page(),
            PageRow::OpenInEditor => self.edit_file(),
            PageRow::Update(_) => self.update_entry_on_page(),
            PageRow::UpdateAll(_) => self.update_all(),
            PageRow::SaveAs => self.save_as(),
            PageRow::Play => self.open_play(&entry),
            PageRow::Build => self.build_target(&entry),
        }
    }

    fn act_on_field(&mut self, entry: &Entry, field: Field) {
        match field.name.as_str() {
            AddonMeta::SIDE_PROPERTY => return self.choose_side_on_page(),
            OVERWRITE_PROPERTY => return self.choose_overwrite(entry),
            _ => {}
        }
        match &field.kind {
            FieldKind::YesOrNo | FieldKind::Choice(_) => self.choose_for_field(entry, field),
            FieldKind::PlatformVersion(platform) => self.pick_version(entry, &field, *platform),
            FieldKind::Text | FieldKind::Number => {
                self.start_typing(field.name, field.kind, field.value);
            }
        }
    }

    fn open_preview(&mut self, entry: &Entry) {
        if let Some(path) = disk_path(entry) {
            self.preview(entry.id.clone(), path);
        }
    }

    fn open_version(&mut self, entry: &Entry, field: &'static str) {
        match self.version_is_picked_from_a_list(entry) {
            true => self.open_versions_of_entry(entry),
            false => {
                let written = entry.version.clone();
                self.start_typing(field.to_owned(), FieldKind::Text, written);
            }
        }
    }

    pub(crate) fn set_field(&mut self, entry: &Entry, name: String, value: Option<FieldValue>) {
        self.edit(Edit::SetField {
            id: entry.id.clone(),
            name,
            value,
        });
    }

    fn choose_side_on_page(&mut self) {
        let Some(entry) = self.entry_on_page().filter(|entry| entry.actions.set_side) else {
            return;
        };
        self.select_page_row(|row| {
            matches!(row, PageRow::Side)
                || matches!(row, PageRow::Field(field) if field.name == AddonMeta::SIDE_PROPERTY)
        });
        let written = Some(entry.side.own);
        self.choose_side(SideOf::Entries(vec![entry.id]), written);
    }

    fn update_entry_on_page(&mut self) {
        let Some(entry) = self.entry_on_page() else {
            return;
        };
        match self.is_the_pack(&entry.id) {
            true => self.update_all(),
            false => self.update_entries(vec![entry.id]),
        }
    }

    pub(crate) fn start_typing(&mut self, field: String, kind: FieldKind, written: Option<String>) {
        if let Some(page) = self.entry_page_mut() {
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
                if let Some(page) = self.entry_page_mut() {
                    page.typing = None;
                }
            }
            KeyCode::Enter => self.write_typed(),
            _ => {
                if let Some(typing) = self.entry_page_mut().and_then(|page| page.typing.as_mut()) {
                    typing.input.handle_event(&Event::Key(key));
                }
            }
        }
    }

    fn write_typed(&mut self) {
        let Some(entry) = self.entry_on_page() else {
            return;
        };
        let Some(typing) = self.entry_page().and_then(|page| page.typing.as_ref()) else {
            return;
        };
        let text = typing.input.value().trim().to_owned();
        let field = typing.field.clone();
        let value = match (text.is_empty(), &typing.kind) {
            (true, _) => None,
            (false, FieldKind::Number) => match text.parse() {
                Ok(number) => Some(FieldValue::Number(number)),
                Err(_) => return self.complain(format!("{field} is a number")),
            },
            (false, _) => Some(FieldValue::Text(text)),
        };
        if let Some(page) = self.entry_page_mut() {
            page.typing = None;
        }
        self.set_field(&entry, field, value);
    }
}
