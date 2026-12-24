use mcman_edit::{Edit, Entry, EntryId, Field, FieldKind, FieldValue};
use mcman_model::addons::AddonMeta;
use mcman_ops::editing::has_project_page;
use mcman_types::Side;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};
use tui_input::{backend::crossterm::EventHandler, Input};

use crate::app::{
    disk_path,
    entry_page::{PageRow, Typing},
    keys::moved,
    project_of, App, Page,
};

pub(crate) const OVERWRITE_PROPERTY: &str = "meta:overwrite";

fn next_side(side: Side) -> Side {
    match side {
        Side::Client => Side::Server,
        Side::Server => Side::Both,
        Side::Both => Side::Client,
    }
}

impl App {
    pub(crate) fn on_entry_page_key(&mut self, key: KeyEvent) {
        if self.entry_page().is_some_and(|page| page.typing.is_some()) {
            return self.on_typing_key(key);
        }
        match key.code {
            KeyCode::Esc
            | KeyCode::Backspace
            | KeyCode::Tab
            | KeyCode::Left
            | KeyCode::Char('h') => self.back(),
            KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') => self.act_on_page_row(),
            KeyCode::Char('d') | KeyCode::Delete => self.remove_on_page(),
            KeyCode::Char('r') | KeyCode::F(2) => self.rename_on_page(),
            KeyCode::Char('s') => self.cycle_side(),
            KeyCode::Char('m') => self.choose_new_folder(),
            KeyCode::Char('u') => self.update_entry_on_page(),
            KeyCode::Char('w') => self.save_from_anywhere(),
            KeyCode::Char('p') => self.play_the_target(),
            KeyCode::Char('b') => self.build_the_target(),
            KeyCode::Char('?') => self.open_page(Page::Help { scroll: 0 }),
            code => {
                let count = self.selectable_page_rows().len();
                let page_rows = self.page_rows;
                if let Some(page) = self.entry_page_mut() {
                    page.selected = moved(page.selected, code, count, page_rows);
                }
            }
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
            PageRow::Problem(_) | PageRow::Info(..) => {}
            PageRow::From(_) => self.open_preview(&entry),
            PageRow::Version(field) => self.open_version(&entry, field),
            PageRow::Minecraft(platform) => {
                if let Some(version) = platform.field("version").cloned() {
                    self.act_on_field(&platform, version);
                }
            }
            PageRow::Side => self.cycle_side(),
            PageRow::Folder => self.choose_new_folder(),
            PageRow::Field(field) => self.act_on_field(&entry, field),
            PageRow::Overwrite => self.toggle_overwrite(&entry),
            PageRow::NeededBy(id, _) => self.go_to_entry(id),
            PageRow::Source { .. } => {
                self.open_project_of_entry(&entry);
            }
            PageRow::Remove => self.remove_on_page(),
            PageRow::OpenInEditor => self.edit_file(),
            PageRow::Update(_) => self.update_entry_on_page(),
            PageRow::UpdateAll(_) => self.update_all(),
            PageRow::Gets(_) => self.open_target_gets(entry.id),
            PageRow::Play => self.open_play(&entry),
            PageRow::Build => self.build_target(&entry),
        }
    }

    fn go_to_entry(&mut self, id: EntryId) {
        if self.has_panel() {
            self.back();
            self.reveal(&id);
        }
        self.open_entry(id);
    }

    fn act_on_field(&mut self, entry: &Entry, field: Field) {
        match field.name.as_str() {
            AddonMeta::SIDE_PROPERTY => return self.cycle_side(),
            OVERWRITE_PROPERTY => return self.toggle_overwrite(entry),
            _ => {}
        }
        match &field.kind {
            FieldKind::YesOrNo => {
                let yes = field.value.as_deref() == Some("yes");
                let value = Some(FieldValue::YesOrNo(!yes));
                self.set_field(entry, field.name, value);
            }
            FieldKind::Choice(choices) => self.pick_choice(entry, &field, choices),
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
        let has_releases = project_of(entry).is_some_and(|(source, _)| has_project_page(source));
        match has_releases {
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

    fn toggle_overwrite(&mut self, entry: &Entry) {
        let unwritten = entry.overwrite.inherited.unwrap_or(true);
        let wanted = !entry.overwrite.own.unwrap_or(unwritten);
        let value = (wanted != unwritten).then_some(FieldValue::YesOrNo(wanted));

        self.set_field(entry, OVERWRITE_PROPERTY.to_owned(), value);
    }

    pub(crate) fn cycle_side(&mut self) {
        let Some(entry) = self.entry_on_page().filter(|entry| entry.actions.set_side) else {
            return;
        };
        let choices = self.document.side_choices();
        let unwritten = entry.side.inherited.unwrap_or(Side::Both);
        let next = next_side(entry.side.own.unwrap_or(unwritten));
        let is_unwritten = next == unwritten && choices.contains(&None);
        let side = (!is_unwritten).then_some(next);

        self.edit(Edit::SetSide { id: entry.id, side });
    }

    fn update_entry_on_page(&mut self) {
        if let Some(entry) = self.entry_on_page() {
            self.update_entries(vec![entry.id]);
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
