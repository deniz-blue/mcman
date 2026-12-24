use mcman_edit::{introduced_problems, Edit, EntryId, FieldValue, PackDocument};
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};
use tui_input::{backend::crossterm::EventHandler, Input};

use crate::app::{keys::moved, new_node::build_path, App, Page};

pub struct Folder {
    pub path: String,
    pub words: &'static str,
}

pub(crate) struct NameToType {
    pub field: String,
    pub already_typed: String,
    pub when_empty: Option<String>,
    pub folders: Vec<Folder>,
}

pub struct Naming {
    pub id: EntryId,
    pub node: &'static str,
    pub input: Input,
    pub highlighted: usize,
    pub folders: Vec<Folder>,
    field: String,
    when_empty: Option<String>,
    has_moved_through_suggestions: bool,
    undo_to: usize,
}

impl Naming {
    pub fn suggestions(&self) -> Vec<&Folder> {
        let wanted = self.input.value().trim().to_ascii_lowercase();
        let mut found: Vec<&Folder> = self
            .folders
            .iter()
            .filter(|folder| folder.path.to_ascii_lowercase().contains(&wanted))
            .collect();
        found.sort_by_key(|folder| !folder.path.to_ascii_lowercase().starts_with(&wanted));

        found
    }

    pub fn hint(&self) -> &str {
        let location = match self.node {
            "include" => "path or URL",
            _ => "",
        };

        self.when_empty.as_deref().unwrap_or(location)
    }

    fn name(&self) -> Option<String> {
        let typed = self.input.value().trim();
        let typed = match self.node {
            "dir" => typed.trim_end_matches('/'),
            _ => typed,
        };
        let suggestions = self.suggestions();
        let highlighted = suggestions
            .get(self.highlighted)
            .filter(|_| typed.is_empty() || self.has_moved_through_suggestions);

        highlighted
            .map(|folder| folder.path.clone())
            .or_else(|| (!typed.is_empty()).then(|| typed.to_owned()))
            .or_else(|| self.when_empty.clone())
    }

    fn start_over_in_the_suggestions(&mut self) {
        self.highlighted = 0;
        self.has_moved_through_suggestions = false;
    }
}

impl App {
    pub(crate) fn naming(&self) -> Option<&Naming> {
        match self.page() {
            Page::Naming(naming) => Some(naming),
            _ => None,
        }
    }

    fn naming_mut(&mut self) -> Option<&mut Naming> {
        match self.page_mut()? {
            Page::Naming(naming) => Some(naming),
            _ => None,
        }
    }

    pub(crate) fn ask_for_the_name(
        &mut self,
        node: &'static str,
        id: EntryId,
        undo_to: usize,
        wanted: NameToType,
    ) {
        self.open_page(Page::Naming(Box::new(Naming {
            id,
            node,
            input: Input::new(wanted.already_typed),
            highlighted: 0,
            folders: wanted.folders,
            field: wanted.field,
            when_empty: wanted.when_empty,
            has_moved_through_suggestions: false,
            undo_to,
        })));
    }

    pub(crate) fn on_naming_key(&mut self, key: KeyEvent) {
        self.notice = None;
        match key.code {
            KeyCode::Esc => return self.back(),
            KeyCode::Enter => {
                if let Some(name) = self.naming().and_then(Naming::name) {
                    self.write_name(name);
                }
                return;
            }
            _ => {}
        }
        let Some(naming) = self.naming_mut() else {
            return;
        };
        let count = naming.suggestions().len();
        match key.code {
            KeyCode::Up | KeyCode::Down if count > 0 => {
                naming.highlighted = moved(naming.highlighted, key.code, count, 1);
                naming.has_moved_through_suggestions = true;
            }
            KeyCode::Tab => {
                let completed = naming
                    .suggestions()
                    .get(naming.highlighted)
                    .map(|folder| folder.path.clone());
                if let Some(path) = completed {
                    naming.input = Input::new(path);
                    naming.start_over_in_the_suggestions();
                }
            }
            _ => {
                let changed = naming.input.handle_event(&Event::Key(key));
                if changed.is_some_and(|changed| changed.value) {
                    naming.start_over_in_the_suggestions();
                }
            }
        }
    }

    pub(crate) fn paste_into_the_name(&mut self, text: &str) -> bool {
        let Some(naming) = self.naming_mut() else {
            return false;
        };
        for character in text.chars() {
            naming
                .input
                .handle(tui_input::InputRequest::InsertChar(character));
        }
        naming.start_over_in_the_suggestions();

        true
    }

    pub(crate) fn create_suggested(&mut self, index: usize) {
        let path = self.naming().and_then(|naming| {
            naming
                .suggestions()
                .get(index)
                .map(|folder| folder.path.clone())
        });
        if let Some(path) = path {
            self.write_name(path);
        }
    }

    fn write_name(&mut self, name: String) {
        let Some(naming) = self.naming() else {
            return;
        };
        let (id, field, undo_to) = (naming.id.clone(), naming.field.clone(), naming.undo_to);
        let Some(entry) = self.entry_by_id(&id) else {
            return;
        };
        let written = |field: &str| entry.field(field)?.value.clone();
        let old = written(&field);

        if old.as_ref() != Some(&name) {
            let was_built_from_the_name = written("path")
                .zip(old)
                .is_some_and(|(path, old)| path == build_path(&old));
            let set = |field: &str, value: String| Edit::SetField {
                id: id.clone(),
                name: field.to_owned(),
                value: Some(FieldValue::Text(value)),
            };
            if self.edit(set(&field, name.clone())).is_none() {
                return;
            }
            if was_built_from_the_name {
                self.edit(set("path", build_path(&name)));
            }
        }
        let Some((before, _)) = self.history.get(undo_to) else {
            return;
        };
        let mistakes = introduced_problems(before.problems(), self.document.problems());
        if let Some(mistake) = mistakes.first() {
            return self.complain(mistake);
        }
        self.history.truncate(undo_to + 1);
        self.pages.pop();
        self.reveal(&id);
    }

    pub(crate) fn take_back_if_unnamed(&mut self, closed: Page) {
        let Page::Naming(naming) = closed else {
            return;
        };
        self.history.truncate(naming.undo_to + 1);
        if let Some((document, cursor)) = self.history.pop() {
            self.document = document;
            self.cursor = cursor;
            self.reread();
        }
    }

    pub(crate) fn document_as_kept(&self) -> &dyn PackDocument {
        let before = self.pages.iter().find_map(|page| match page {
            Page::Naming(naming) => self.history.get(naming.undo_to),
            _ => None,
        });

        before.map_or(self.document.as_ref(), |(before, _)| before.as_ref())
    }
}
