use std::path::{Path, PathBuf};

use mcman_editing::{find::local::typed_path, save_as::left_behind_by_saving_as};
use mcman_ops::convert::PACKS_THAT_CAN_BE_WRITTEN;
use ratatui::{
    crossterm::event::{Event, KeyCode, KeyEvent},
    layout::{Constraint, Layout, Margin, Rect},
    style::Style,
    text::{Line, Span},
    Frame,
};
use tui_input::{backend::crossterm::EventHandler, Input};

use super::{
    behaviour::{DrawFromTheApp, HasKeyTable, PageBehaviour},
    keys::{KeyTable, PageKey, ENTER, ESCAPE_KEY},
    requests::PageRequest,
    Page,
};
use crate::{
    app::{
        crumbs::{crumb, Crumb, Go},
        movement::Movable,
        pack::KnownPack,
        ui::Ui,
        App,
    },
    icons::Icon,
    view::{
        bold,
        text::{ScrolledText, TextScroll},
        text_field,
    },
    worker::{SaveCommand, WorkerRequest},
};

const SAVING_AS: &str = "saving";

pub struct SaveAsPage {
    pub input: Input,
    pub problem: Option<String>,
    pub left_behind: Vec<String>,
    pub scroll: TextScroll,
}

impl HasKeyTable for SaveAsPage {
    const KEYS: KeyTable<Self> = KeyTable(&[
        PageKey {
            shortcuts: ENTER,
            words: |page, _, _| {
                Some(if page.left_behind.is_empty() {
                    "save"
                } else {
                    "save anyway"
                })
            },
            run: Some(|_, _, _| PageRequest::SaveUnderTheTypedName),
        },
        PageKey {
            shortcuts: ESCAPE_KEY,
            words: |_, _, _| Some("cancel"),
            run: Some(|_, _, _| PageRequest::Back),
        },
        PageKey::SCROLL,
    ]);
    const A_KEY_CLEARS_THE_NOTICE: bool = true;

    fn press_unlisted(&mut self, key: KeyEvent, _pack: &KnownPack) -> Option<PageRequest> {
        if matches!(
            key.code,
            KeyCode::Up | KeyCode::Down | KeyCode::PageUp | KeyCode::PageDown
        ) {
            return None;
        }
        let changed = self.input.handle_event(&Event::Key(key));
        if changed.is_some_and(|changed| changed.value) {
            self.forget_what_was_checked();
        }

        Some(PageRequest::Nothing)
    }
}

impl SaveAsPage {
    fn of(pack: &KnownPack) -> Self {
        let path =
            std::path::absolute(pack.file_path()).unwrap_or_else(|_| pack.file_path().to_owned());

        Self {
            input: Input::new(path.display().to_string()),
            problem: None,
            left_behind: Vec::new(),
            scroll: TextScroll::default(),
        }
    }

    fn forget_what_was_checked(&mut self) {
        self.problem = None;
        self.left_behind.clear();
    }

    fn output_to_write(&mut self, pack: &KnownPack) -> Option<PathBuf> {
        let typed = self.input.value().trim();
        if typed.is_empty() {
            return None;
        }
        let folder = pack.file_path().parent().unwrap_or(Path::new(""));
        let output = typed_path(folder, typed);
        if output.exists() {
            self.problem = Some(format!("`{}` already exists", output.display()));
            return None;
        }
        if !self.left_behind.is_empty() {
            return Some(output);
        }
        match left_behind_by_saving_as(&pack.file, pack.document.as_ref(), &output) {
            Ok(left_behind) => {
                self.left_behind = left_behind;

                self.left_behind.is_empty().then_some(output)
            }
            Err(error) => {
                self.problem = Some(error.to_string());

                None
            }
        }
    }

    fn lines(&self, ui: &Ui) -> Vec<Line<'static>> {
        let mut lines = vec![
            Line::default(),
            Line::styled(PACKS_THAT_CAN_BE_WRITTEN, ui.colors.dim),
        ];
        if let Some(problem) = &self.problem {
            let problem = ui.icons().before(Icon::Error, problem);
            lines.push(Line::default());
            lines.push(Line::styled(problem, ui.colors.bad));
        }
        if !self.left_behind.is_empty() {
            lines.push(Line::default());
            lines.push(Line::styled("Not carried over as it is", bold()));
            lines.extend(self.left_behind.iter().cloned().map(Line::raw));
        }

        lines
    }
}

impl App {
    pub(crate) fn save_as(&mut self) {
        if self.jobs.busy.is_some() {
            return;
        }
        let page = SaveAsPage::of(&self.pack);
        self.open_page(Page::SaveAs(Box::new(page)));
    }

    pub(crate) fn save_under_the_typed_name(&mut self) {
        if self.jobs.busy.is_some() {
            return;
        }
        let Some(Page::SaveAs(page)) = self.pages.last_mut() else {
            return;
        };
        let Some(output) = page.output_to_write(&self.pack) else {
            return;
        };
        self.jobs.busy = Some(SAVING_AS);
        self.jobs.ask(WorkerRequest::Save(SaveCommand::WriteAs {
            file: self.pack.file.clone(),
            document: self.pack.document.duplicate(),
            output,
        }));
    }
}

impl PageBehaviour for SaveAsPage {
    fn movable(&mut self, _pack: &KnownPack, _ui: &Ui) -> Option<Movable<'_>> {
        Some(Movable::Text(&mut self.scroll.row))
    }

    fn draw(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        _pack: &KnownPack,
        ui: &mut Ui,
    ) -> Option<DrawFromTheApp> {
        let [title, field, rest] = Layout::vertical([
            Constraint::Length(2),
            Constraint::Length(1),
            Constraint::Fill(1),
        ])
        .areas(area);
        let [title, field] = [title, field].map(|row| row.inner(Margin::new(1, 0)));
        let [prompt, typed] =
            Layout::horizontal([Constraint::Length(2), Constraint::Fill(1)]).areas(field);
        let mark = format!("{} ", ui.icons().icon(Icon::Prompt));

        frame.render_widget(Line::styled("Save as", bold()), title);
        frame.render_widget(Span::styled(mark, ui.colors.accent), prompt);
        frame.buffer_mut().set_style(field, ui.colors.selected);
        let cursor = text_field(frame, typed, &self.input, Span::default(), Style::new());
        frame.set_cursor_position(cursor);

        let lines = ScrolledText(self.lines(ui));
        frame.render_stateful_widget(lines, rest, &mut self.scroll);
        ui.drawn.page_can_scroll = self.scroll.can_scroll;

        None
    }

    fn add_crumbs(&self, _app: &App, depth: usize, crumbs: &mut Vec<Crumb>) {
        crumbs.push(crumb(Icon::Save, "save as", Go::Depth(depth)));
    }

    fn text_input(&mut self) -> Option<&mut Input> {
        Some(&mut self.input)
    }

    fn text_edited(&mut self) -> Option<PageRequest> {
        self.forget_what_was_checked();

        None
    }
}
