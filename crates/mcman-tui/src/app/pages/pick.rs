use mcman_edit::EntryId;
use mcman_editing::platform_versions::PlatformVersion;
use ratatui::{
    crossterm::event::{Event, KeyCode, KeyEvent},
    layout::Rect,
    text::{Line, Span},
    Frame,
};
use tui_input::{backend::crossterm::EventHandler, Input};
use unicode_width::UnicodeWidthStr;

use super::{
    behaviour::{AfterReload, DrawFromTheApp, HasKeyTable, PageBehaviour},
    keys::{KeyTable, PageKey, ENTER, ESCAPE_KEY},
    requests::PageRequest,
};
use crate::{
    app::{
        crumbs::{crumb, Crumb, Go},
        jobs::Awaited,
        movement::Movable,
        pack::KnownPack,
        ui::Ui,
        App, PickOption,
    },
    icons::Icon,
    view::list::{label_row::LabelRow, text_row::TextRow, ItemList, ListPosition},
};

const BETWEEN_COLUMNS: usize = 3;

pub struct PickPage {
    pub id: EntryId,
    pub field: String,
    pub options: Vec<PickOption>,
    pub(crate) awaited: Awaited<Result<Vec<PlatformVersion>, String>>,
    pub problem: Option<String>,
    pub typed: Option<Input>,
    pub selected: usize,
    pub written: Option<String>,
}

impl HasKeyTable for PickPage {
    const KEYS: KeyTable<Self> = KeyTable(&[
        PageKey {
            shortcuts: ENTER,
            words: |_, _, _| Some("choose"),
            run: Some(|page, _, _| page.pick()),
        },
        PageKey {
            shortcuts: ESCAPE_KEY,
            words: |_, _, _| Some("back"),
            run: Some(|_, _, _| PageRequest::Back),
        },
    ]);

    fn press_unlisted(&mut self, key: KeyEvent, _pack: &KnownPack) -> Option<PageRequest> {
        let is_empty = self
            .typed
            .as_ref()
            .is_none_or(|input| input.value().is_empty());

        match key.code {
            KeyCode::Backspace if is_empty => Some(PageRequest::Back),
            KeyCode::Char(_) | KeyCode::Backspace | KeyCode::Left | KeyCode::Right
                if self.typed.is_some() =>
            {
                self.type_into_the_field(key);
                Some(PageRequest::Nothing)
            }
            KeyCode::Left | KeyCode::Char('h') => Some(PageRequest::Back),
            KeyCode::Char(' ') => Some(self.pick()),
            _ => None,
        }
    }
}

impl PickPage {
    pub(crate) fn select_the_written(&mut self) {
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
            shown.push(PickOption::new(typed, "as typed", Some(typed.to_owned())));
        }

        shown
    }

    fn pick(&self) -> PageRequest {
        match self.shown().into_iter().nth(self.selected) {
            Some(chosen) => PageRequest::Picked {
                entry: self.id.clone(),
                field: self.field.clone(),
                value: chosen.value,
            },
            None => PageRequest::Nothing,
        }
    }

    fn type_into_the_field(&mut self, key: KeyEvent) {
        let changed = self
            .typed
            .as_mut()
            .and_then(|input| input.handle_event(&Event::Key(key)));
        if changed.is_some_and(|changed| changed.value) {
            self.selected = 0;
        }
    }

    fn list(&self, ui: &Ui) -> ItemList {
        let shown = self.shown();
        let selected = self.selected.min(shown.len().saturating_sub(1));
        let labels = shown.iter().map(|option| option.label.width()).max();
        let column = labels.unwrap_or(0) + BETWEEN_COLUMNS;
        let mut list: ItemList = shown
            .into_iter()
            .enumerate()
            .map(|(index, option)| {
                let gap = " ".repeat(column.saturating_sub(option.label.width()));
                let note = Span::styled(option.note, ui.colors.dim);
                let line = Line::from(vec![Span::raw(option.label), Span::raw(gap), note]);

                LabelRow::new(index, line)
            })
            .collect();
        if let Some(status) = self.status(ui) {
            list.push(TextRow::new(status));
        }

        list.at(ListPosition::Selected(selected))
    }

    fn status(&self, ui: &Ui) -> Option<Line<'static>> {
        let icons = ui.icons();

        match &self.problem {
            Some(problem) => {
                let problem = icons.before(Icon::Error, problem);
                Some(Line::styled(problem, ui.colors.bad))
            }
            None => self.awaited.is_waiting().then(|| ui.busy_line()),
        }
    }

    fn draw_field(&self, frame: &mut Frame, area: Rect, ui: &Ui) -> Rect {
        let Some(input) = &self.typed else {
            return area;
        };
        let prompt = Span::raw(format!(" {} ", ui.icons().icon(Icon::Prompt)));
        let typed = match input.value() {
            "" => Span::styled("type to find", ui.colors.dim),
            typed => Span::raw(typed),
        };
        let line = Line::from(vec![prompt, typed]);
        frame.render_widget(line, Rect { height: 1, ..area });

        Rect {
            y: area.y + 1.min(area.height),
            height: area.height.saturating_sub(1),
            ..area
        }
    }
}

impl PageBehaviour for PickPage {
    fn receive(&mut self) -> PageRequest {
        match self.awaited.take_if_arrived() {
            Some(Ok(versions)) => {
                let listed = versions.into_iter().map(|version| {
                    let value = Some(version.version.clone());

                    PickOption::new(&version.version, version.note, value)
                });
                self.options.extend(listed);
                self.select_the_written();
            }
            Some(Err(problem)) => self.problem = Some(problem),
            None => {}
        }

        PageRequest::Nothing
    }

    fn movable(&mut self, _pack: &KnownPack, _ui: &Ui) -> Option<Movable<'_>> {
        let length = self.shown().len();

        Some(Movable::List {
            selected: &mut self.selected,
            length,
        })
    }

    fn draw(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        _pack: &KnownPack,
        ui: &mut Ui,
    ) -> Option<DrawFromTheApp> {
        let list = self.list(ui);
        let under_the_field = self.draw_field(frame, area, ui);
        frame.render_stateful_widget(list, under_the_field, ui);

        None
    }

    fn add_crumbs(&self, _app: &App, depth: usize, crumbs: &mut Vec<Crumb>) {
        crumbs.push(crumb(None, self.label(), Go::Depth(depth)));
    }

    fn text_input(&mut self) -> Option<&mut Input> {
        self.typed.as_mut()
    }

    fn text_edited(&mut self) -> Option<PageRequest> {
        self.selected = 0;

        None
    }

    fn choose_selected_row(&mut self, _pack: &KnownPack, _ui: &mut Ui) -> Option<PageRequest> {
        Some(self.pick())
    }

    fn rows_per_notch(&self) -> isize {
        1
    }

    fn leaves_room_for_the_panel(&self, depth: usize) -> bool {
        depth > 0
    }

    fn after_a_reload(&mut self) -> AfterReload<'_> {
        AfterReload::Follows(&mut self.id)
    }
}
