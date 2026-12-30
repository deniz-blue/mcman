use std::path::{Path, PathBuf};

use mcman_editing::{find::local::typed_path, save_as::left_behind_by_saving_as};
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use tui_input::Input;

use crate::{
    app::{keys::scrolled, App, Page},
    worker::{SaveCommand, WorkerRequest},
};

pub(crate) const SAVING_AS: &str = "saving";

pub struct SaveAsPage {
    pub input: Input,
    pub problem: Option<String>,
    pub left_behind: Vec<String>,
    pub scroll: u16,
}

impl App {
    pub(crate) fn save_as(&mut self) {
        if self.busy.is_some() {
            return;
        }
        let path =
            std::path::absolute(self.file_path()).unwrap_or_else(|_| self.file_path().to_owned());
        self.open_page(Page::SaveAs(Box::new(SaveAsPage {
            input: Input::new(path.display().to_string()),
            problem: None,
            left_behind: Vec::new(),
            scroll: 0,
        })));
    }

    fn save_as_page(&mut self) -> Option<&mut SaveAsPage> {
        match self.page_mut()? {
            Page::SaveAs(page) => Some(page),
            _ => None,
        }
    }

    pub(crate) fn on_save_as_key(&mut self, key: KeyEvent) {
        self.notice = None;
        match key.code {
            KeyCode::Esc => self.back(),
            KeyCode::Enter => self.confirm_save_as(),
            code @ (KeyCode::Up | KeyCode::Down | KeyCode::PageUp | KeyCode::PageDown) => {
                let rows = self.page_rows;
                if let Some(page) = self.save_as_page() {
                    page.scroll = scrolled(page.scroll, code, rows);
                }
            }
            _ => self.type_into_focused_input(key),
        }
    }

    fn confirm_save_as(&mut self) {
        if self.busy.is_some() {
            return;
        }
        let folder = self
            .file_path()
            .parent()
            .unwrap_or(Path::new(""))
            .to_owned();
        let Some(page) = self.save_as_page() else {
            return;
        };
        let typed = page.input.value().trim().to_owned();
        let was_listed = !page.left_behind.is_empty();
        if typed.is_empty() {
            return;
        }
        let output = typed_path(&folder, &typed);
        if output.exists() {
            page.problem = Some(format!("`{}` already exists", output.display()));
            return;
        }
        if was_listed {
            return self.write_as(output);
        }
        match left_behind_by_saving_as(&self.file, self.document.as_ref(), &output) {
            Ok(left_behind) if left_behind.is_empty() => self.write_as(output),
            Ok(left_behind) => {
                if let Some(page) = self.save_as_page() {
                    page.left_behind = left_behind;
                }
            }
            Err(error) => {
                if let Some(page) = self.save_as_page() {
                    page.problem = Some(error.to_string());
                }
            }
        }
    }

    fn write_as(&mut self, output: PathBuf) {
        self.busy = Some(SAVING_AS);
        self.commands
            .push(WorkerRequest::Save(SaveCommand::WriteAs {
                file: self.file.clone(),
                document: self.document.duplicate(),
                output,
            }));
    }
}
