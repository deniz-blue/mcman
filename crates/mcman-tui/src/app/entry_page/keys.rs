use kdl::KdlValue;
use mcman_edit::{Edit, Entry, EntryField, FieldKind};
use mcman_model::addons::AddonMeta;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};
use tui_input::{backend::crossterm::EventHandler, Input};

use crate::{
    app::{
        commands::{
            Screen, UserCommand, BUILD, DELETE, ENTRY_PAGE_COMMANDS, ENTRY_PAGE_FOOTER_COMMANDS,
            MOVE, PLAY, SAVE_AS, SIDE, UPDATE,
        },
        disk_path,
        entry_page::{version_is_picked_from_a_list, EntryPage, PageRow, Typing},
        pack::KnownPack,
        pages::{PageKeys, PageRequest},
        ui::Ui,
        App, ValueMenu,
    },
    view::footer::{command_hints, Hints},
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

impl PageKeys for EntryPage {
    fn press(&mut self, key: KeyEvent, pack: &KnownPack, ui: &mut Ui) -> Option<PageRequest> {
        ui.notice = None;
        let Some(entry) = pack.entry_by_id(&self.id) else {
            return Some(PageRequest::Back);
        };
        if self.typing.is_some() {
            return Some(self.press_while_typing(key, ui));
        }
        match key.code {
            KeyCode::Esc | KeyCode::Backspace | KeyCode::Tab => Some(PageRequest::Back),
            KeyCode::Left | KeyCode::Char('h') => {
                Some(if self.step_between_buttons(pack, &entry, -1) {
                    PageRequest::Nothing
                } else {
                    PageRequest::Back
                })
            }
            KeyCode::Right | KeyCode::Char('l') => {
                Some(if self.step_between_buttons(pack, &entry, 1) {
                    PageRequest::Nothing
                } else {
                    PageRequest::ActOnEntryPageRow(self.selected)
                })
            }
            KeyCode::Enter => Some(PageRequest::ActOnEntryPageRow(self.selected)),
            code => UserCommand::on_key(ENTRY_PAGE_COMMANDS, code.into())
                .map(PageRequest::RunOnTheOpenedEntry),
        }
    }

    fn footer_hints(&self, app: &App, hints: &mut Hints) {
        if self.typing.is_some() {
            return hints.enter_and_esc("set", "cancel");
        }
        if let Some(entry) = app.pack.entry_by_id(&self.id) {
            let screen = Screen::EntryPage(&entry);
            command_hints(app, screen, &ENTRY_PAGE_FOOTER_COMMANDS, hints);
        }
        hints.back();
    }
}

impl EntryPage {
    fn step_between_buttons(&mut self, pack: &KnownPack, entry: &Entry, by: isize) -> bool {
        let rows = PageRow::selectable_of(pack, entry);
        let is_a_button = |at: usize| rows.get(at).is_some_and(PageRow::is_a_button);
        if !is_a_button(self.selected) {
            return false;
        }
        let beside = self.selected.checked_add_signed(by);
        match beside.filter(|beside| is_a_button(*beside)) {
            Some(beside) => {
                self.selected = beside;
                true
            }
            None => by > 0,
        }
    }

    fn press_while_typing(&mut self, key: KeyEvent, ui: &mut Ui) -> PageRequest {
        match key.code {
            KeyCode::Esc => self.typing = None,
            KeyCode::Enter => return self.write_typed(ui),
            _ => {
                if let Some(typing) = &mut self.typing {
                    typing.input.handle_event(&Event::Key(key));
                }
            }
        }

        PageRequest::Nothing
    }

    fn write_typed(&mut self, ui: &mut Ui) -> PageRequest {
        let Some(typing) = &self.typing else {
            return PageRequest::Nothing;
        };
        let text = typing.input.value().trim().to_owned();
        let field = typing.field.clone();
        let is_a_number = typing.kind == FieldKind::Number;
        let value = match (text.is_empty(), is_a_number) {
            (true, _) => None,
            (false, true) => match text.parse::<i128>() {
                Ok(number) => Some(number.into()),
                Err(_) => {
                    ui.complain(format!("{field} is a number"));
                    return PageRequest::Nothing;
                }
            },
            (false, false) => Some(text.into()),
        };
        self.typing = None;

        PageRequest::SetField {
            entry: self.id.clone(),
            field,
            value,
        }
    }
}

impl App {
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
        let field = match field.name.as_str() {
            AddonMeta::SIDE_PROPERTY => return self.pick_side(Screen::EntryPage(entry)),
            OVERWRITE_PROPERTY => self.pack.overwrite_field(entry),
            _ => field,
        };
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
        if let Some(page) = self.entry_page_mut() {
            page.typing = Some(Typing {
                field,
                kind,
                input: Input::new(written.unwrap_or_default()),
            });
        }
    }
}
