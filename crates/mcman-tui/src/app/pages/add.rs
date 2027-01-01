use mcman_editing::addable::kind_label;
use std::time::{Duration, Instant};

use mcman_edit::{Entry, EntryId, InsertionPoint};
use mcman_editing::{
    additions::PlannedAddons,
    project_page::{PageRequest as ProjectPageRequest, ProjectPage},
};
use mcman_model::{addons::AddonKind, project_kind::ProjectKind};
use ratatui::{layout::Rect, Frame};
use tui_input::Input;

use self::draw::SearchView;
use super::{
    behaviour::{DrawFromTheApp, PageBehaviour},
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
    view::addon_icon,
};

pub(crate) mod draw;
mod keys;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddFocus {
    Types,
    Input,
    Results,
}

pub struct AddPage {
    pub input: Input,
    pub sources: Vec<AddonKind>,
    pub source: usize,
    pub kind: ProjectKind,
    pub destination: Option<Vec<String>>,
    pub results: Results,
    pub due: Option<Instant>,
    pub opens_the_only_result: bool,
    pub focus: AddFocus,
    pub(crate) beside: PagesBeside,
}

#[derive(Clone)]
pub(crate) struct AddChoices {
    pub kind: ProjectKind,
    pub source: AddonKind,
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
    pub(crate) fn take_the_kind_of(&mut self, planned: &PlannedAddons) {
        let primary = planned.iter().flatten().next();

        if let Some(kind) = primary.and_then(|addon| addon.kind) {
            self.kind = kind;
        }
    }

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
        let source = self.source;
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

    pub(crate) fn among_mut(pages: &mut [Page]) -> Option<&mut Self> {
        pages.iter_mut().rev().find_map(|page| match page {
            Page::Add(add) => Some(add.as_mut()),
            _ => None,
        })
    }

    pub fn source(&self) -> AddonKind {
        self.sources[self.source]
    }

    pub(crate) fn switch_source(&mut self, to: usize) {
        self.source = to % self.sources.len();
        self.results = Results::default();
        self.opens_the_only_result = false;
        self.search_after(Duration::ZERO);
    }

    pub(crate) fn search_after(&mut self, pause: Duration) {
        self.due = Some(Instant::now() + pause);
        self.results.searching = true;
    }

    pub(crate) fn offer(&mut self, sources: Vec<AddonKind>) {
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
        let source = self.source();
        let folder = self.kind.install_folder(source);

        holder_at(
            &pack.entries,
            &self.place(pack, tree, folder, source),
            folder,
        )
    }
}

impl PageBehaviour for AddPage {
    fn receive(&mut self) -> PageRequest {
        let opens_at_once =
            self.results.receive() && self.opens_the_only_result && self.results.found.len() == 1;
        if !opens_at_once {
            return PageRequest::Nothing;
        }

        PageRequest::OpenResult {
            is_without_asking: false,
        }
    }

    fn movable(&mut self, _pack: &KnownPack, _ui: &Ui) -> Option<Movable<'_>> {
        Some(Movable::List {
            length: self.results.found.len(),
            selected: &mut self.results.selected,
        })
    }

    fn draw(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        pack: &KnownPack,
        ui: &mut Ui,
    ) -> Option<DrawFromTheApp> {
        let view = SearchView {
            page: self,
            pack,
            has_keys: true,
        };
        view.draw(frame, area, ui);

        None
    }

    fn add_crumbs(&self, app: &App, depth: usize, crumbs: &mut Vec<Crumb>) {
        if app.pack.is_browsing() {
            return;
        }
        let source = self.source();
        let icon = addon_icon(source, "", false);
        app.add_destination_crumbs(crumbs);
        crumbs.push(crumb(icon, kind_label(source), Go::Depth(depth)));
    }

    fn text_input(&mut self) -> Option<&mut Input> {
        Some(&mut self.input)
    }

    fn text_edited(&mut self) -> Option<PageRequest> {
        Some(PageRequest::SearchAsTyped)
    }

    fn choose_selected_row(&mut self, _pack: &KnownPack, _ui: &mut Ui) -> Option<PageRequest> {
        Some(PageRequest::OpenResult {
            is_without_asking: false,
        })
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
