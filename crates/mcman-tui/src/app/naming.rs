use std::borrow::Cow;

use mcman_edit::{introduced_problems, kdl::KdlPack, Edit, EntryId, PackDocument};
use ratatui::{
    crossterm::event::{KeyCode, KeyEvent},
    layout::Rect,
    Frame,
};
use tui_input::Input;

use crate::{
    app::{
        changes::problem_line,
        crumbs::Crumb,
        movement::Movable,
        new_node::build_path,
        pack::KnownPack,
        pages::{AfterReload, DrawFromTheApp, PageBehaviour, PageKeys, PageRequest, Popup},
        ui::Ui,
        App, Movement, Page,
    },
    view::{
        footer::{naming_hints, Hints},
        suggestions, tree_layout,
    },
};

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
        let location = match self.node {
            "include" => "path or URL",
            _ => "",
        };

        self.when_empty.as_deref().unwrap_or(location)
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
}

impl App {
    pub(crate) fn naming(&self) -> Option<&Naming> {
        match self.page()? {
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
            folders: wanted.folders,
            field: wanted.field,
            when_empty: wanted.when_empty,
            moved_to: None,
            undo_to,
        })));
    }

    pub(crate) fn on_naming_key(&mut self, key: KeyEvent) {
        self.ui.notice = None;
        match key.code {
            KeyCode::Esc => return self.back(),
            KeyCode::Enter => {
                if let Some(name) = self.naming().and_then(Naming::name) {
                    self.write_name(&name);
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
                let next = match (naming.highlighted(), key.code) {
                    (Some(at), code) => {
                        Movement::of(code).map_or(at, |movement| movement.in_list(at, count, 1))
                    }
                    (None, KeyCode::Up) => count - 1,
                    (None, _) => 0,
                };
                naming.moved_to = Some(next);
            }
            KeyCode::Tab => {
                let completed = naming.suggested_path(naming.highlighted().unwrap_or(0));
                if let Some(path) = completed {
                    naming.input = Input::new(path);
                    naming.moved_to = None;
                }
            }
            _ => self.type_into_focused_input(key),
        }
    }

    pub(crate) fn create_suggested(&mut self, index: usize) {
        let path = self
            .naming()
            .and_then(|naming| naming.suggested_path(index));
        if let Some(path) = path {
            self.write_name(&path);
        }
    }

    fn write_name(&mut self, name: &str) {
        let Some(naming) = self.naming() else {
            return;
        };
        let (id, field, undo_to) = (naming.id.clone(), naming.field.clone(), naming.undo_to);
        let Some(entry) = self.pack.entry_by_id(&id) else {
            return;
        };
        let fields = self.pack.document.fields(&entry.id);
        let written = |name: &str| {
            fields
                .iter()
                .find(|field| field.name == name)?
                .value
                .clone()
        };
        let old = written(&field);

        if old.as_deref() != Some(name) {
            let was_built_from_the_name = written("path")
                .zip(old)
                .is_some_and(|(path, old)| path == build_path(&old));
            let set = |field: &str, value: String| Edit::SetField {
                id: id.clone(),
                name: field.to_owned(),
                value: Some(value.into()),
            };
            if self.edit(&set(&field, name.to_owned())).is_none() {
                return;
            }
            if was_built_from_the_name {
                self.edit(&set("path", build_path(name)));
            }
        }
        let Some((before, _)) = self.pack.history.get(undo_to) else {
            return;
        };
        if let Some(after) = self.pack.document.manifest() {
            let known = before.manifest().map(KdlPack::problems).unwrap_or_default();
            let mistakes = introduced_problems(known, after.problems());
            if let Some(mistake) = mistakes.first() {
                let mistake = problem_line(after, mistake);

                return self.ui.complain(mistake);
            }
        }
        self.pack.history.truncate(undo_to + 1);
        self.pages.pop();
        self.reveal(&id);
    }

    pub(crate) fn take_back_if_unnamed(&mut self, naming: Naming) {
        self.pack.history.truncate(naming.undo_to + 1);
        if let Some((document, cursor)) = self.pack.history.pop() {
            self.pack.document = document;
            self.tree.cursor = cursor;
            self.reread();
        }
    }

    pub(crate) fn document_as_kept(&self) -> &dyn PackDocument {
        let before = self.pages.iter().find_map(|page| match page {
            Page::Naming(naming) => self.pack.history.get(naming.undo_to),
            _ => None,
        });

        before.map_or(self.pack.document.as_ref(), |(before, _)| before.as_ref())
    }
}

impl PageKeys for Naming {
    fn press(&mut self, key: KeyEvent, _pack: &KnownPack, _ui: &mut Ui) -> Option<PageRequest> {
        Some(PageRequest::in_app(move |app| app.on_naming_key(key)))
    }

    fn footer_hints(&self, _app: &App, hints: &mut Hints) {
        naming_hints(self, hints);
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
            place: suggestions::place,
            draw: suggestions::draw,
        };

        (!self.suggestions().is_empty()).then_some(popup)
    }

    fn after_a_reload(&mut self) -> AfterReload<'_> {
        AfterReload::Closes
    }

    fn close(self: Box<Self>) -> Option<PageRequest> {
        Some(PageRequest::in_app(move |app| {
            app.take_back_if_unnamed(*self);
        }))
    }
}
