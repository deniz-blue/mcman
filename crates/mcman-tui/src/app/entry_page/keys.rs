use kdl::KdlValue;
use mcman_edit::{Edit, Entry, EntryField, FieldKind};
use mcman_model::addons::AddonMeta;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use tui_input::Input;

use crate::app::{
    commands::{
        Screen, UserCommand, BUILD, DELETE, ENTRY_PAGE_COMMANDS, MOVE, PLAY, SAVE_AS, SIDE, UPDATE,
    },
    disk_path,
    entry_page::{version_is_picked_from_a_list, PageRow, Typing},
    App, ValueMenu,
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

fn row_a_line_away(rows: &[PageRow], selected: usize, by: isize) -> usize {
    if selected >= rows.len() {
        return rows.len().saturating_sub(1);
    }

    if by < 0 {
        match start_of_line(rows, selected) {
            0 => selected,
            start => start_of_line(rows, start - 1),
        }
    } else {
        match end_of_line(rows, selected) + 1 {
            below if below < rows.len() => below,
            _ => selected,
        }
    }
}

impl App {
    pub(crate) fn on_entry_page_key(&mut self, key: KeyEvent) {
        let Some(page) = self.entry_page() else {
            return;
        };
        let (selected, is_typing) = (page.selected, page.typing.is_some());
        let Some(entry) = self.entry_on_page() else {
            return self.back();
        };
        if is_typing {
            return self.on_typing_key(&entry, key);
        }
        match key.code {
            KeyCode::Esc | KeyCode::Backspace | KeyCode::Tab => self.back(),
            KeyCode::Left | KeyCode::Char('h') => {
                if !self.step_between_buttons(&entry, selected, -1) {
                    self.back();
                }
            }
            KeyCode::Right | KeyCode::Char('l') => {
                if !self.step_between_buttons(&entry, selected, 1) {
                    self.act_on_page_row(&entry, selected);
                }
            }
            KeyCode::Enter => self.act_on_page_row(&entry, selected),
            code => match UserCommand::on_key(ENTRY_PAGE_COMMANDS, code.into()) {
                Some(command) => command.run(self, Screen::EntryPage(&entry)),
                None => self.move_by_key(code),
            },
        }
    }

    pub(crate) fn step_a_line_of_the_entry_page(&mut self, by: isize) {
        let Some(selected) = self.entry_page().map(|page| page.selected) else {
            return;
        };
        let Some(entry) = self.entry_on_page() else {
            return;
        };
        let rows = PageRow::selectable_of(&self.pack, &entry);
        self.select(row_a_line_away(&rows, selected, by));
    }

    fn step_between_buttons(&mut self, entry: &Entry, selected: usize, by: isize) -> bool {
        let rows = PageRow::selectable_of(&self.pack, entry);
        let is_a_button = |at: usize| rows.get(at).is_some_and(PageRow::is_a_button);
        if !is_a_button(selected) {
            return false;
        }
        let beside = selected.checked_add_signed(by);
        match beside.filter(|beside| is_a_button(*beside)) {
            Some(beside) => {
                self.select(beside);
                true
            }
            None => by > 0,
        }
    }

    pub(crate) fn act_on_page_row(&mut self, entry: &Entry, index: usize) {
        let Some(row) = PageRow::selectable_of(&self.pack, entry)
            .into_iter()
            .nth(index)
        else {
            return;
        };
        let screen = Screen::EntryPage(entry);
        match row {
            PageRow::Problem(_) | PageRow::Heading(_) | PageRow::Info(..) => {}
            PageRow::From(_) => self.open_preview(entry),
            PageRow::Version(field) => self.open_version(entry, field),
            PageRow::Side => SIDE.run(self, screen),
            PageRow::Move => MOVE.run(self, screen),
            PageRow::Field(field) => self.act_on_field(entry, field),
            PageRow::Overwrite => self.choose_overwrite(entry),
            PageRow::Listed(id) => self.open_entry(id),
            PageRow::Source { .. } => {
                self.open_project_of_entry(entry);
            }
            PageRow::Remove => DELETE.run(self, screen),
            PageRow::OpenInEditor => {
                if let Some(path) = disk_path(entry) {
                    self.ui.edit_file(path);
                }
            }
            PageRow::Update(_) | PageRow::UpdateAll(_) => UPDATE.run(self, screen),
            PageRow::SaveAs => SAVE_AS.run(self, screen),
            PageRow::Play => PLAY.run(self, screen),
            PageRow::Build => BUILD.run(self, screen),
        }
    }

    fn act_on_field(&mut self, entry: &Entry, field: EntryField) {
        match field.name.as_str() {
            AddonMeta::SIDE_PROPERTY => return self.pick_side(Screen::EntryPage(entry)),
            OVERWRITE_PROPERTY => return self.choose_overwrite(entry),
            _ => {}
        }
        match &field.kind {
            FieldKind::YesOrNo | FieldKind::Choice(_) => {
                self.ui.value_menu = ValueMenu::for_field(entry, field);
            }
            FieldKind::PlatformVersion(platform) => self.pick_version(entry, &field, *platform),
            FieldKind::Text | FieldKind::Number => {
                self.start_typing(field.name, field.kind, field.value);
            }
        }
    }

    fn open_preview(&mut self, entry: &Entry) {
        if let Some(file) = self.previewed_file(entry) {
            self.preview(entry.id.clone(), file);
        }
    }

    fn open_version(&mut self, entry: &Entry, field: &'static str) {
        if version_is_picked_from_a_list(entry) {
            self.open_versions_of_entry(entry);
        } else {
            let written = entry.version.clone();
            self.start_typing(field.to_owned(), FieldKind::Text, written);
        }
    }

    pub(crate) fn set_field(&mut self, entry: &Entry, name: String, value: Option<KdlValue>) {
        self.edit(&Edit::SetField {
            id: entry.id.clone(),
            name,
            value,
        });
    }

    pub(crate) fn start_typing(&mut self, field: String, kind: FieldKind, written: Option<String>) {
        self.set_typing(Some(Typing {
            field,
            kind,
            input: Input::new(written.unwrap_or_default()),
        }));
    }

    fn set_typing(&mut self, typing: Option<Typing>) {
        if let Some(page) = self.entry_page_mut() {
            page.typing = typing;
        }
    }

    fn on_typing_key(&mut self, entry: &Entry, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => self.set_typing(None),
            KeyCode::Enter => self.write_typed(entry),
            _ => self.type_into_focused_input(key),
        }
    }

    fn write_typed(&mut self, entry: &Entry) {
        let Some(typing) = self.entry_page().and_then(|page| page.typing.as_ref()) else {
            return;
        };
        let text = typing.input.value().trim().to_owned();
        let field = typing.field.clone();
        let is_a_number = typing.kind == FieldKind::Number;
        let value = match (text.is_empty(), is_a_number) {
            (true, _) => None,
            (false, true) => match text.parse::<i128>() {
                Ok(number) => Some(number.into()),
                Err(_) => return self.ui.complain(format!("{field} is a number")),
            },
            (false, false) => Some(text.into()),
        };
        self.set_typing(None);
        self.set_field(entry, field, value);
    }
}
