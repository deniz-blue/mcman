use std::borrow::Cow;

use mcman_edit::EntryId;
use ratatui::{
    crossterm::event::{Event, KeyCode, KeyEvent},
    layout::Rect,
    style::Modifier,
    text::{Line, Span},
    Frame,
};
use tui_input::{backend::crossterm::EventHandler, Input};

use super::{
    behaviour::{AfterReload, DrawFromTheApp, HasKeyTable, PageBehaviour, Popup},
    keys::{KeyTable, PageKey, ENTER, ESCAPE_KEY, TAB},
    requests::PageRequest,
};
use crate::{
    app::{crumbs::Crumb, movement::Movable, pack::KnownPack, ui::Ui, App, Movement},
    icons::Icon,
    view::{
        popup::{self, Anchor, Menu, MenuColumns, MenuRow},
        tinted, tree_layout,
    },
};

mod writing;

const SEPARATOR: &str = "/";
const MOST_SHOWN: usize = 10;

#[derive(Clone)]
pub struct Folder {
    pub path: Cow<'static, str>,
    pub words: &'static str,
}

impl Folder {
    pub(crate) const fn new(path: &'static str, words: &'static str) -> Self {
        Self {
            path: Cow::Borrowed(path),
            words,
        }
    }
}

pub(crate) struct NameToType {
    pub field: String,
    pub already_typed: String,
    pub when_empty: Option<String>,
    pub folders: Vec<Folder>,
}

impl NameToType {
    pub(crate) fn new(field: String, already_typed: &str, when_empty: Option<String>) -> Self {
        Self {
            field,
            already_typed: already_typed.to_owned(),
            when_empty,
            folders: Vec::new(),
        }
    }
}

pub struct Naming {
    pub id: EntryId,
    pub node: &'static str,
    pub input: Input,
    pub folders: Vec<Folder>,
    field: String,
    when_empty: Option<String>,
    pub(crate) moved_to: Option<usize>,
    undo_to: usize,
}

impl HasKeyTable for Naming {
    const KEYS: KeyTable<Self> = KeyTable(&[
        PageKey {
            shortcuts: ENTER,
            words: |_, _, _| Some("create"),
            run: Some(|page, _, _| {
                page.name()
                    .map_or(PageRequest::Nothing, PageRequest::WriteName)
            }),
        },
        PageKey {
            shortcuts: TAB,
            words: |page, _, _| (!page.suggestions().is_empty()).then_some("complete"),
            run: Some(|page, _, _| {
                page.complete();
                PageRequest::Nothing
            }),
        },
        PageKey {
            shortcuts: ESCAPE_KEY,
            words: |_, _, _| Some("cancel"),
            run: Some(|_, _, _| PageRequest::Back),
        },
    ]);
    const A_KEY_CLEARS_THE_NOTICE: bool = true;

    fn press_unlisted(&mut self, key: KeyEvent, _pack: &KnownPack) -> Option<PageRequest> {
        let count = self.suggestions().len();
        match key.code {
            KeyCode::Up | KeyCode::Down if count > 0 => {
                self.highlight_the_next(key.code, count);
            }
            _ => {
                let changed = self.input.handle_event(&Event::Key(key));
                if changed.is_some_and(|changed| changed.value) {
                    self.moved_to = None;
                }
            }
        }

        Some(PageRequest::Nothing)
    }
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

    fn suggested_path(&self, at: usize) -> Option<String> {
        self.suggestions()
            .get(at)
            .map(|folder| folder.path.to_string())
    }

    pub fn hint(&self) -> &str {
        let wanted = match self.node {
            "include" => self.field.as_str(),
            _ => "",
        };

        self.when_empty.as_deref().unwrap_or(wanted)
    }

    pub fn highlighted(&self) -> Option<usize> {
        let taken_untyped = || self.typed().is_empty().then_some(0);

        self.moved_to
            .or_else(taken_untyped)
            .filter(|at| *at < self.suggestions().len())
    }

    fn typed(&self) -> &str {
        let typed = self.input.value().trim();

        match self.node {
            "dir" => typed.trim_end_matches('/'),
            _ => typed,
        }
    }

    fn name(&self) -> Option<String> {
        let typed = self.typed();

        self.highlighted()
            .and_then(|at| self.suggested_path(at))
            .or_else(|| (!typed.is_empty()).then(|| typed.to_owned()))
            .or_else(|| self.when_empty.clone())
    }

    fn highlight_the_next(&mut self, code: KeyCode, count: usize) {
        let next = match (self.highlighted(), code) {
            (Some(at), code) => {
                Movement::of(code).map_or(at, |movement| movement.in_list(at, count, 1))
            }
            (None, KeyCode::Up) => count - 1,
            (None, _) => 0,
        };
        self.moved_to = Some(next);
    }

    fn complete(&mut self) {
        let completed = self.suggested_path(self.highlighted().unwrap_or(0));
        if let Some(path) = completed {
            self.input = Input::new(path);
            self.moved_to = None;
        }
    }

    fn menu(&self, ui: &Ui) -> Menu {
        let unmatched: Vec<MenuRow> = self
            .folders
            .iter()
            .map(|folder| folder.row(ui, ""))
            .collect();
        let typed = self.input.value().trim();
        let rows = self
            .suggestions()
            .into_iter()
            .map(|folder| folder.row(ui, typed))
            .collect();

        Menu {
            columns: MenuColumns::fitting(&unmatched),
            rows,
            selected: self.highlighted(),
        }
    }

    fn place_the_menu(&self, ui: &Ui, area: Rect, anchor: Anchor) -> Rect {
        let menu = self.menu(ui);
        let width = menu.columns.width();
        let shown = menu.rows.len().min(MOST_SHOWN);
        let at_most = self.folders.len().min(MOST_SHOWN);

        popup::place(area, anchor, width, shown, at_most)
    }
}

impl Folder {
    fn row(&self, ui: &Ui, typed: &str) -> MenuRow {
        let icons = ui.icons();
        let icon = if icons.has_pictures() {
            Span::styled(
                icons.icon(Icon::FolderClosed),
                tinted(ui, Icon::FolderClosed),
            )
        } else {
            Span::default()
        };
        let lower = self.path.to_ascii_lowercase();
        let found = lower.find(&typed.to_ascii_lowercase()).unwrap_or_default();
        let (before, rest) = self.path.split_at(found);
        let (matched, after) = rest.split_at(typed.len().min(rest.len()));

        MenuRow {
            icons: vec![icon],
            label: Line::from(vec![
                Span::raw(before.to_owned()),
                Span::styled(matched.to_owned(), Modifier::BOLD),
                Span::raw(format!("{after}{SEPARATOR}")),
            ]),
            note: Span::styled(self.words, ui.colors.dim),
        }
    }
}

impl PageBehaviour for Naming {
    fn movable(&mut self, _pack: &KnownPack, _ui: &Ui) -> Option<Movable<'_>> {
        None
    }

    fn draw(
        &mut self,
        _frame: &mut Frame,
        _area: Rect,
        _pack: &KnownPack,
        _ui: &mut Ui,
    ) -> Option<DrawFromTheApp> {
        Some(tree_layout::draw)
    }

    fn add_crumbs(&self, _app: &App, _depth: usize, _crumbs: &mut Vec<Crumb>) {}

    fn text_input(&mut self) -> Option<&mut Input> {
        Some(&mut self.input)
    }

    fn text_edited(&mut self) -> Option<PageRequest> {
        self.moved_to = None;

        None
    }

    fn leaves_room_for_the_panel(&self, depth: usize) -> bool {
        depth == 0
    }

    fn popup(&self) -> Option<Popup> {
        let popup = Popup {
            place: |app, area, anchor| {
                app.naming().map_or_else(Rect::default, |naming| {
                    naming.place_the_menu(&app.ui, area, anchor)
                })
            },
            draw: |frame, place, app| {
                if let Some(menu) = app.naming().map(|naming| naming.menu(&app.ui)) {
                    menu.draw(frame, place, app);
                }
            },
        };

        (!self.suggestions().is_empty()).then_some(popup)
    }

    fn after_a_reload(&mut self) -> AfterReload<'_> {
        AfterReload::Closes
    }

    fn close(self: Box<Self>) -> Option<PageRequest> {
        Some(PageRequest::TakeBackTheUnnamed {
            undo_to: self.undo_to,
        })
    }
}
