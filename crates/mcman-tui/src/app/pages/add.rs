use std::time::Instant;

use mcman_edit::{Entry, EntryId, InsertionPoint};
use mcman_editing::{
    project_page::{PageRequest as ProjectPageRequest, ProjectPage},
    source_kind::SourceKind,
};
use mcman_model::{
    addons::{AddonKind, AddonSource},
    project_kind::ProjectKind,
};
use ratatui::{
    crossterm::event::{KeyCode, KeyEvent},
    layout::Rect,
    Frame,
};
use tui_input::Input;

use super::{
    behaviour::{DrawFromTheApp, PageBehaviour, PageKeys},
    requests::PageRequest,
    Page, Results,
};
use crate::{
    app::{
        changes::{entry_at_name_path, name_paths},
        crumbs::{crumb, Crumb, Go},
        movement::Movable,
        pack::KnownPack,
        tree::TreePage,
        ui::Ui,
        App, PagesBeside,
    },
    view::{
        addon_icon,
        footer::{result_hints, Hints},
        results,
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddFocus {
    Types,
    Input,
    Results,
}

pub struct AddPage {
    pub input: Input,
    pub sources: Vec<SourceKind>,
    pub source: usize,
    pub kind: ProjectKind,
    pub destination: Option<Vec<String>>,
    pub results: Results,
    pub due: Option<Instant>,
    pub opens_the_only_result: bool,
    pub added: Vec<AddonSource>,
    pub focus: AddFocus,
    pub(crate) beside: PagesBeside,
}

#[derive(Clone)]
pub(crate) struct AddChoices {
    pub kind: ProjectKind,
    pub source: SourceKind,
    pub destination: Option<Vec<String>>,
    pub beside: Option<Vec<String>>,
}

fn chosen_place(entries: &[Entry], destination: Option<&[String]>) -> Option<InsertionPoint> {
    let wanted = destination?;
    if wanted.is_empty() {
        return Some(InsertionPoint::End);
    }
    let mut paths = Vec::new();
    name_paths(entries, &[], Entry::holds_entries, &mut paths);

    paths
        .into_iter()
        .find(|(_, path)| path == wanted)
        .map(|(id, _)| InsertionPoint::Into(id))
}

fn holder_at(entries: &[Entry], place: &InsertionPoint, folder: &str) -> Option<EntryId> {
    place
        .holders(entries, folder)
        .last()
        .map(|holder| holder.id.clone())
}

impl AddChoices {
    pub(crate) fn place(
        &self,
        pack: &KnownPack,
        folder: &str,
        source: AddonKind,
    ) -> InsertionPoint {
        chosen_place(&pack.entries, self.destination.as_deref()).unwrap_or_else(|| {
            let beside = self.beside.as_deref();
            let beside = beside.and_then(|path| entry_at_name_path(&pack.entries, path));

            InsertionPoint::for_new_addon(&pack.entries, beside, folder, source)
        })
    }

    pub(crate) fn folder_shown(&self, pack: &KnownPack) -> Option<EntryId> {
        let source = self.source.addon_kind();
        let folder = self.kind.install_folder(source);

        holder_at(&pack.entries, &self.place(pack, folder, source), folder)
    }
}

impl AddPage {
    pub(crate) fn among(pages: &[Page]) -> Option<&Self> {
        pages.iter().rev().find_map(|page| match page {
            Page::Add(add) => Some(add.as_ref()),
            _ => None,
        })
    }

    pub fn source(&self) -> SourceKind {
        self.sources[self.source]
    }

    pub(crate) fn offer(&mut self, sources: Vec<SourceKind>) {
        let chosen = self.source();
        self.sources = sources;
        self.source = self
            .sources
            .iter()
            .position(|source| *source == chosen)
            .unwrap_or_default();
    }

    pub fn focused(&self) -> AddFocus {
        match self.focus {
            AddFocus::Results if self.results.found.is_empty() => AddFocus::Input,
            focus => focus,
        }
    }

    pub(crate) fn place(
        &self,
        pack: &KnownPack,
        tree: &TreePage,
        folder: &str,
        source: AddonKind,
    ) -> InsertionPoint {
        chosen_place(&pack.entries, self.destination.as_deref()).unwrap_or_else(|| {
            let beside = tree.anchor_for_placing(pack);

            InsertionPoint::for_new_addon(&pack.entries, beside, folder, source)
        })
    }

    pub(crate) fn folder_shown(&self, pack: &KnownPack, tree: &TreePage) -> Option<EntryId> {
        let source = self.source().addon_kind();
        let folder = self.kind.install_folder(source);

        holder_at(
            &pack.entries,
            &self.place(pack, tree, folder, source),
            folder,
        )
    }
}

impl PageKeys for AddPage {
    fn press(&mut self, key: KeyEvent, _pack: &KnownPack, _ui: &mut Ui) -> Option<PageRequest> {
        Some(PageRequest::in_app(move |app| app.on_add_key(key)))
    }

    fn footer_hints(&self, app: &App, hints: &mut Hints) {
        if self.focused() != AddFocus::Types {
            result_hints(app, self.results.current(), hints);
        }
        if app.pack.is_browsing() {
            return hints.word("esc", "quit", KeyCode::Esc);
        }
        hints.control("ctrl+t", "into", 't');
        hints.back();
    }
}

impl PageBehaviour for AddPage {
    fn movable(&mut self, _pack: &KnownPack, _ui: &Ui) -> Option<Movable<'_>> {
        Some(Movable::List {
            length: self.results.found.len(),
            selected: &mut self.results.selected,
        })
    }

    fn draw(
        &mut self,
        _frame: &mut Frame,
        _area: Rect,
        _pack: &KnownPack,
        _ui: &mut Ui,
    ) -> Option<DrawFromTheApp> {
        Some(results::add)
    }

    fn add_crumbs(&self, app: &App, depth: usize, crumbs: &mut Vec<Crumb>) {
        if app.pack.is_browsing() {
            return;
        }
        let source = self.source();
        let icon = addon_icon(source.addon_kind(), "", false);
        app.add_destination_crumbs(crumbs);
        crumbs.push(crumb(icon, source.name(), Go::Depth(depth)));
    }

    fn text_input(&mut self) -> Option<&mut Input> {
        Some(&mut self.input)
    }

    fn text_edited(&mut self) -> Option<PageRequest> {
        Some(PageRequest::in_app(|app| app.typed_into_add(false)))
    }

    fn choose_selected_row(&mut self, _pack: &KnownPack, _ui: &mut Ui) -> Option<PageRequest> {
        Some(PageRequest::in_app(|app| app.open_result(false)))
    }

    fn rows_of_a_jump(&self, rows_on_screen: usize) -> usize {
        rows_on_screen / 2
    }

    fn take_in_project_page(
        &mut self,
        request: &ProjectPageRequest,
        page: &Result<Box<ProjectPage>, String>,
    ) {
        self.beside.take_in(request, page);
    }
}
