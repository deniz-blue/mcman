use std::path::{Path, PathBuf};

use mcman_editing::{find::local::typed_path, save_as::left_behind_by_saving_as};
use ratatui::{
    crossterm::event::{KeyCode, KeyEvent},
    layout::Rect,
    Frame,
};
use tui_input::Input;

use crate::{
    app::{
        crumbs::{crumb, Crumb, Go},
        movement::Movable,
        pack::KnownPack,
        pages::{DrawFromTheApp, PageBehaviour, PageKeys, PageRequest},
        ui::Ui,
        App, Page,
    },
    icons::Icon,
    view::{
        footer::{save_as_hints, Hints},
        save_as,
        text::TextScroll,
    },
    worker::{SaveCommand, WorkerRequest},
};

pub(crate) const SAVING_AS: &str = "saving";

pub struct SaveAsPage {
    pub input: Input,
    pub problem: Option<String>,
    pub left_behind: Vec<String>,
    pub scroll: TextScroll,
}

impl App {
    pub(crate) fn save_as(&mut self) {
        if self.ui.busy.is_some() {
            return;
        }
        let path = std::path::absolute(self.pack.file_path())
            .unwrap_or_else(|_| self.pack.file_path().to_owned());
        self.open_page(Page::SaveAs(Box::new(SaveAsPage {
            input: Input::new(path.display().to_string()),
            problem: None,
            left_behind: Vec::new(),
            scroll: TextScroll::default(),
        })));
    }

    fn save_as_page(&mut self) -> Option<&mut SaveAsPage> {
        match self.page_mut()? {
            Page::SaveAs(page) => Some(page),
            _ => None,
        }
    }

    pub(crate) fn on_save_as_key(&mut self, key: KeyEvent) {
        self.ui.notice = None;
        match key.code {
            KeyCode::Esc => self.back(),
            KeyCode::Enter => self.confirm_save_as(),
            code @ (KeyCode::Up | KeyCode::Down | KeyCode::PageUp | KeyCode::PageDown) => {
                self.move_by_key(code);
            }
            _ => self.type_into_focused_input(key),
        }
    }

    fn confirm_save_as(&mut self) {
        if self.ui.busy.is_some() {
            return;
        }
        let folder = self
            .pack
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
        match left_behind_by_saving_as(&self.pack.file, self.pack.document.as_ref(), &output) {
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
        self.ui.busy = Some(SAVING_AS);
        self.ui
            .worker_requests
            .push(WorkerRequest::Save(SaveCommand::WriteAs {
                file: self.pack.file.clone(),
                document: self.pack.document.duplicate(),
                output,
            }));
    }
}

impl PageKeys for SaveAsPage {
    fn press(&mut self, key: KeyEvent, _pack: &KnownPack, _ui: &mut Ui) -> Option<PageRequest> {
        Some(PageRequest::in_app(move |app| app.on_save_as_key(key)))
    }

    fn footer_hints(&self, app: &App, hints: &mut Hints) {
        save_as_hints(app, self, hints);
    }
}

impl PageBehaviour for SaveAsPage {
    fn movable(&mut self, _pack: &KnownPack, _ui: &Ui) -> Option<Movable<'_>> {
        Some(Movable::Text(&mut self.scroll.row))
    }

    fn draw(
        &mut self,
        _frame: &mut Frame,
        _area: Rect,
        _pack: &KnownPack,
        _ui: &mut Ui,
    ) -> Option<DrawFromTheApp> {
        Some(save_as::draw)
    }

    fn add_crumbs(&self, _app: &App, depth: usize, crumbs: &mut Vec<Crumb>) {
        crumbs.push(crumb(Icon::Save, "save as", Go::Depth(depth)));
    }

    fn text_input(&mut self) -> Option<&mut Input> {
        Some(&mut self.input)
    }

    fn text_edited(&mut self) -> Option<PageRequest> {
        self.problem = None;
        self.left_behind.clear();

        None
    }
}
