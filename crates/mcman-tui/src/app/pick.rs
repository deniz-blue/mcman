use mcman_edit::{Choice, Entry, EntryId, EntryKind, Field, FieldValue};
use mcman_model::platform::PlatformKind;
use mcman_ops::editing::PlatformVersion;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};
use tui_input::{backend::crossterm::EventHandler, Input};

use crate::{
    app::{confirm::lineage, keys::moved, App, Page},
    worker::Command,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickOption {
    pub label: String,
    pub note: String,
    pub value: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersionsWanted {
    pub platform: PlatformKind,
    pub minecraft: Option<String>,
}

pub struct PickPage {
    pub id: EntryId,
    pub field: String,
    pub options: Vec<PickOption>,
    pub waiting_for: Option<VersionsWanted>,
    pub problem: Option<String>,
    pub typed: Option<Input>,
    pub selected: usize,
    pub written: Option<String>,
}

impl PickPage {
    fn select_the_written(&mut self) {
        let written = self
            .shown()
            .iter()
            .position(|option| option.value == self.written);
        self.selected = written.unwrap_or_default();
    }

    pub(crate) fn label(&self) -> &str {
        self.field.trim_start_matches("meta:")
    }

    pub(crate) fn shown(&self) -> Vec<PickOption> {
        let typed = self.typed.as_ref().map_or("", |input| input.value().trim());
        let mut shown: Vec<PickOption> = self
            .options
            .iter()
            .filter(|option| option.label.contains(typed))
            .cloned()
            .collect();

        if !typed.is_empty() && !shown.iter().any(|option| option.label == typed) {
            shown.push(PickOption {
                label: typed.to_owned(),
                note: "as typed".to_owned(),
                value: Some(typed.to_owned()),
            });
        }

        shown
    }
}

fn option(name: &str, note: &str, default: Option<&str>) -> PickOption {
    let is_default = default == Some(name);
    let note = match is_default {
        true => format!("{note} (default)"),
        false => note.to_owned(),
    };

    PickOption {
        label: name.to_owned(),
        note,
        value: (!is_default).then(|| name.to_owned()),
    }
}

impl App {
    pub(crate) fn pick_choice(&mut self, entry: &Entry, field: &Field, choices: &[Choice]) {
        let default = field.default.as_deref();
        let current = field.value.as_deref().or(default);
        let selected = choices
            .iter()
            .position(|choice| Some(choice.name) == current)
            .unwrap_or_default();
        let options = choices
            .iter()
            .map(|choice| option(choice.name, choice.meaning, default))
            .collect();

        self.open_page(Page::Pick(Box::new(PickPage {
            id: entry.id.clone(),
            field: field.name.clone(),
            options,
            waiting_for: None,
            problem: None,
            typed: None,
            selected,
            written: field.value.clone(),
        })));
    }

    fn minecraft_around(&self, id: &EntryId) -> Option<String> {
        let above = lineage(&self.entries, id).unwrap_or_default();
        let minecraft = |siblings: &[Entry]| {
            siblings
                .iter()
                .filter(|entry| entry.kind == EntryKind::Platform)
                .filter(|entry| entry.name == PlatformKind::Minecraft.type_name())
                .find_map(|entry| entry.version.clone())
        };

        above
            .iter()
            .rev()
            .skip(1)
            .find_map(|entry| minecraft(&entry.children))
            .or_else(|| minecraft(&self.entries))
            .or_else(|| self.header.minecraft.clone())
    }

    pub(crate) fn pick_version(&mut self, entry: &Entry, field: &Field, platform: PlatformKind) {
        let wanted = VersionsWanted {
            platform,
            minecraft: self.minecraft_around(&entry.id),
        };
        let newest = (!field.required).then(|| PickOption {
            label: "newest".to_owned(),
            note: String::new(),
            value: None,
        });
        self.commands
            .push(Command::PlatformVersions(wanted.clone()));
        self.open_page(Page::Pick(Box::new(PickPage {
            id: entry.id.clone(),
            field: field.name.clone(),
            options: newest.into_iter().collect(),
            waiting_for: Some(wanted),
            problem: None,
            typed: Some(Input::default()),
            selected: 0,
            written: field.value.clone(),
        })));
    }

    pub(crate) fn versions_listed(
        &mut self,
        wanted: VersionsWanted,
        found: Result<Vec<PlatformVersion>, String>,
    ) {
        for page in &mut self.pages {
            let Page::Pick(pick) = page else {
                continue;
            };
            if pick.waiting_for.as_ref() != Some(&wanted) {
                continue;
            }
            pick.waiting_for = None;
            match &found {
                Ok(versions) => {
                    let listed = versions.iter().map(|version| PickOption {
                        label: version.version.clone(),
                        note: version.note.to_owned(),
                        value: Some(version.version.clone()),
                    });
                    pick.options.extend(listed);
                    pick.select_the_written();
                }
                Err(problem) => pick.problem = Some(problem.clone()),
            }
        }
    }

    pub(crate) fn pick_page(&self) -> Option<&PickPage> {
        match self.page() {
            Page::Pick(pick) => Some(pick),
            _ => None,
        }
    }

    pub(crate) fn pick_page_mut(&mut self) -> Option<&mut PickPage> {
        match self.page_mut()? {
            Page::Pick(pick) => Some(pick),
            _ => None,
        }
    }

    pub(crate) fn take_picked(&mut self) {
        let Some(pick) = self.pick_page() else {
            return;
        };
        let Some(chosen) = pick.shown().into_iter().nth(pick.selected) else {
            return;
        };
        let (id, field) = (pick.id.clone(), pick.field.clone());
        self.back();
        if let Some(entry) = self.entry_by_id(&id) {
            self.set_field(&entry, field, chosen.value.map(FieldValue::Text));
        }
    }

    pub(crate) fn on_pick_key(&mut self, key: KeyEvent) {
        let page_rows = self.page_rows;
        let Some(pick) = self.pick_page_mut() else {
            return;
        };
        let count = pick.shown().len();
        let is_typed_into = pick.typed.is_some();
        let is_empty = pick
            .typed
            .as_ref()
            .is_none_or(|input| input.value().is_empty());

        match key.code {
            KeyCode::Enter => self.take_picked(),
            KeyCode::Esc => self.back(),
            KeyCode::Backspace if is_empty => self.back(),
            KeyCode::Char(_) | KeyCode::Backspace | KeyCode::Left | KeyCode::Right
                if is_typed_into =>
            {
                if let Some(input) = &mut pick.typed {
                    let changed = input.handle_event(&Event::Key(key));
                    if changed.is_some_and(|changed| changed.value) {
                        pick.selected = 0;
                    }
                }
            }
            KeyCode::Left | KeyCode::Char('h') => self.back(),
            KeyCode::Char(' ') => self.take_picked(),
            code => pick.selected = moved(pick.selected, code, count, page_rows),
        }
    }
}
