use std::{collections::HashSet, path::PathBuf};

use mcman_edit::{Edit, Entry, EntryId, InsertionPoint};
use mcman_model::addons::AddonMeta;

use ratatui::{crossterm::event::KeyEvent, layout::Rect, Frame};
use tui_input::Input;

use crate::{
    app::{
        commands::Screen,
        crumbs::Crumb,
        disk::path_of,
        movement::{Movable, Movement},
        pack::KnownPack,
        pages::{DrawFromTheApp, PageBehaviour, PageKeys, PageRequest, PanelShows},
        ui::Ui,
        App, CursorRest, DetailsPage, Page, PageRow, PreviewPage, SideOf, SideSetting,
    },
    hits::ClickTarget,
    rows::{below, EntryRow},
    view::{
        footer::{tree_hints, Hints},
        text::TextScroll,
        tree_layout,
    },
    worker::{DiskRead, WorkerRequest},
};

pub(crate) struct TreePage {
    pub folded: HashSet<EntryId>,
    pub marks: HashSet<EntryId>,
    pub held: Option<EntryId>,
    pub cursor: usize,
    pub scroll: usize,
    pub follows_cursor: bool,
    pub filter: Input,
    pub typing_filter: bool,
    pub cursor_rest: CursorRest,
}

impl Default for TreePage {
    fn default() -> Self {
        Self {
            folded: HashSet::new(),
            marks: HashSet::new(),
            held: None,
            cursor: 0,
            scroll: 0,
            follows_cursor: true,
            filter: Input::default(),
            typing_filter: false,
            cursor_rest: CursorRest::default(),
        }
    }
}

impl TreePage {
    pub(crate) fn rows<'a>(&self, pack: &'a KnownPack) -> Vec<EntryRow<'a>> {
        let wanted = self.filter.value().to_lowercase();
        let matches = |entry: &Entry| {
            pack.title(entry).to_lowercase().contains(&wanted)
                || entry.name.to_lowercase().contains(&wanted)
        };

        below(
            &pack.top,
            &pack.entries,
            &self.folded,
            &matches,
            !wanted.is_empty(),
        )
    }
}

impl App {
    pub(crate) fn step(&mut self, by: isize) {
        let last = self.tree.rows(&self.pack).len().saturating_sub(1);
        self.tree.cursor = self.tree.cursor.saturating_add_signed(by).min(last);
        self.tree.follows_cursor = true;
    }

    pub(crate) fn open_or_enter(&mut self) {
        let Some(entry) = self.current() else {
            return;
        };
        if self.pack.is_the_pack(&entry.id) {
            return self.step(1);
        }
        if !entry.holds_entries() {
            if self.has_panel() && self.pack.has_its_own_page(entry) {
                self.open_row();
            }
            return;
        }
        let (id, is_open) = (entry.id.clone(), self.tree.is_open(entry));
        let has_children = !entry.children.is_empty();

        if !is_open {
            self.set_open(&id, true);
        } else if has_children {
            self.step(1);
        }
    }

    pub(crate) fn close_or_leave(&mut self) {
        let rows = self.tree.rows(&self.pack);
        let Some(row) = rows.get(self.tree.cursor) else {
            return;
        };
        if self.pack.is_the_pack(&row.entry.id) {
            return;
        }
        let id = row.entry.id.clone();
        let is_open = !row.entry.children.is_empty() && !self.tree.folded.contains(&id);
        let parent = row
            .parent
            .and_then(|parent| rows.iter().position(|row| row.entry.id == *parent));

        match (is_open, parent) {
            (true, _) => self.set_open(&id, false),
            (false, Some(parent)) => {
                self.tree.cursor = parent;
                self.tree.follows_cursor = true;
            }
            (false, None) => {}
        }
    }

    pub(crate) fn toggle_fold(&mut self) {
        let Some(entry) = self.current() else {
            return;
        };
        if self.pack.can_fold(entry) {
            let (id, is_open) = (entry.id.clone(), self.tree.is_open(entry));
            self.set_open(&id, !is_open);
        }
    }

    fn line_to_the_cursor(&self) -> Vec<EntryId> {
        let line = self
            .current()
            .and_then(|entry| Entry::lineage(&self.pack.entries, &entry.id));

        line.into_iter()
            .flatten()
            .map(|entry| entry.id.clone())
            .collect()
    }

    pub(crate) fn folders_beside_the_cursor(&self) -> Vec<EntryId> {
        let line = self.line_to_the_cursor();
        if line.is_empty() {
            return Vec::new();
        }
        let mut folders = self.pack.folders();
        folders.retain(|folder| !line.contains(folder));

        folders
    }

    pub(crate) fn fold(&mut self, folders: &[EntryId]) {
        let line = self.line_to_the_cursor();
        self.set_all_open(folders, false);
        let rows = self.tree.rows(&self.pack);
        let nearest = line
            .iter()
            .rev()
            .find_map(|id| rows.iter().position(|row| row.entry.id == *id));
        if let Some(row) = nearest {
            self.tree.cursor = row;
            self.tree.follows_cursor = true;
        }
    }

    pub(crate) fn unfold(&mut self, folders: &[EntryId]) {
        let current = self.current().map(|entry| entry.id.clone());
        self.set_all_open(folders, true);
        if let Some(id) = current {
            self.reveal(&id);
        }
    }

    pub(crate) fn toggle_mark(&mut self) {
        let Some(entry) = self.current() else {
            return;
        };
        if !self.pack.document.actions(entry).remove {
            return;
        }
        let id = entry.id.clone();

        if !self.tree.marks.remove(&id) {
            self.tree.marks.insert(id);
        }
        self.step(1);
    }

    fn place_at_cursor(&self, held: &str) -> InsertionPoint {
        match self.tree.anchor_for_placing(&self.pack) {
            None => InsertionPoint::End,
            Some(entry) => {
                if self.pack.document.takes(entry).contains(&held) {
                    InsertionPoint::Into(entry.id.clone())
                } else {
                    InsertionPoint::After(entry.id.clone())
                }
            }
        }
    }

    pub(crate) fn pick_up(&mut self) {
        match self.current() {
            Some(entry) if self.pack.document.actions(entry).relocate => {
                self.tree.held = Some(entry.id.clone());
                self.tree.marks.clear();
            }
            _ => {}
        }
    }

    pub(crate) fn put_down(&mut self) {
        let Some(id) = self.tree.held.take() else {
            return;
        };
        let held = Entry::find(&self.pack.entries, &id).map_or("", |entry| entry.node_name());
        let place = self.place_at_cursor(held);

        if matches!(&place, InsertionPoint::Into(target) | InsertionPoint::After(target) if *target == id)
        {
            return;
        }
        if let Some(moved) = self.edit(&Edit::Move { id, place }) {
            self.reveal(&moved);
        }
    }

    pub(crate) fn reveal(&mut self, id: &EntryId) {
        unfold_down_to(&self.pack.entries, id, &mut self.tree.folded);

        let row = self
            .tree
            .rows(&self.pack)
            .iter()
            .position(|row| row.entry.id == *id);
        if let Some(row) = row {
            self.tree.cursor = row;
            self.tree.follows_cursor = true;
        }
    }

    pub(crate) fn enter_row(&mut self) {
        if self
            .current()
            .is_some_and(|entry| self.pack.can_fold(entry))
        {
            self.toggle_fold();
        } else {
            self.open_row();
        }
    }

    pub(crate) fn open_row(&mut self) {
        let Some(entry) = self.current() else {
            return;
        };
        let id = entry.id.clone();
        if self.pack.has_its_own_page(entry) {
            return self.open_entry(id);
        }
        match path_of(entry).filter(|_| !entry.holds_entries()) {
            Some(path) => self.preview(id, path),
            None => self.open_page(Page::Details(Box::new(DetailsPage {
                id,
                scroll: TextScroll::default(),
            }))),
        }
    }

    pub(crate) fn preview(&mut self, id: EntryId, path: PathBuf) {
        self.ui
            .worker_requests
            .push(WorkerRequest::Disk(DiskRead::Preview(path.clone())));
        self.open_page(Page::Preview(Box::new(PreviewPage {
            id,
            path,
            content: None,
            scroll: TextScroll::default(),
        })));
    }

    pub(crate) fn pick_side(&mut self, screen: Screen) {
        let targets = self.chosen_with_a_side(screen);
        let Some(first) = targets.first() else {
            return;
        };
        let side = first.meta.side;
        let shared = targets.iter().all(|target| target.meta.side == side);
        let written = shared.then_some(SideSetting(side));
        let ids = targets.into_iter().map(|target| target.id).collect();
        if let Screen::EntryPage(entry) = screen {
            self.select_page_row(entry, |row| {
                matches!(row, PageRow::Side)
                    || matches!(row, PageRow::Field(field) if field.name == AddonMeta::SIDE_PROPERTY)
            });
        }

        self.choose_side(SideOf::Entries(ids), written);
    }
}

impl TreePage {
    pub(crate) fn is_open(&self, entry: &Entry) -> bool {
        entry.holds_entries() && !self.folded.contains(&entry.id)
    }

    pub(crate) fn can_fold_any(&self, folders: &[EntryId]) -> bool {
        self.filter.value().is_empty() && folders.iter().any(|id| !self.folded.contains(id))
    }

    pub(crate) fn can_unfold_any(&self, folders: &[EntryId]) -> bool {
        self.filter.value().is_empty() && folders.iter().any(|id| self.folded.contains(id))
    }
}

impl KnownPack {
    pub(crate) fn folders(&self) -> Vec<EntryId> {
        Entry::walk(&self.entries)
            .filter(|entry| self.can_fold(entry))
            .map(|entry| entry.id.clone())
            .collect()
    }

    pub(crate) fn has_its_own_page(&self, entry: &Entry) -> bool {
        self.is_the_pack(&entry.id)
            || entry.is_an_addon()
            || !entry.is_on_disk() && self.document.manifest().is_some()
    }

    pub(crate) fn needed_by(&self, entry: &Entry) -> Vec<String> {
        self.entries_needing(entry)
            .into_iter()
            .map(|(_, name)| name)
            .collect()
    }

    pub(crate) fn entries_needing(&self, entry: &Entry) -> Vec<(EntryId, String)> {
        let mut needing = Vec::new();

        if let Some(info) = self.info(entry) {
            self.collect_needing(&self.entries, &info.project_id, &mut needing);
        }

        needing
    }

    fn collect_needing(
        &self,
        entries: &[Entry],
        project: &str,
        needing: &mut Vec<(EntryId, String)>,
    ) {
        for entry in Entry::walk(entries) {
            let needs = self
                .info(entry)
                .is_some_and(|info| info.requires.iter().any(|id| id == project));
            if needs && !needing.iter().any(|(_, name)| *name == self.title(entry)) {
                needing.push((entry.id.clone(), self.title(entry)));
            }
        }
    }
}

impl Ui {
    pub(crate) fn edit_file(&mut self, path: PathBuf) {
        self.to_open.in_editor = Some(path).filter(|path| path.is_file());
    }
}

fn unfold_down_to(entries: &[Entry], id: &EntryId, folded: &mut HashSet<EntryId>) -> bool {
    entries.iter().any(|entry| {
        let inside = unfold_down_to(&entry.children, id, folded);
        if inside {
            folded.remove(&entry.id);
        }

        inside || entry.id == *id
    })
}

impl PageKeys for TreePage {
    fn press(&mut self, key: KeyEvent, _pack: &KnownPack, _ui: &mut Ui) -> Option<PageRequest> {
        Some(PageRequest::in_app(move |app| app.on_tree_key(key)))
    }

    fn footer_hints(&self, app: &App, hints: &mut Hints) {
        if self.held.is_some() {
            hints.enter_and_esc("put down", "cancel");
        } else {
            tree_hints(app, hints);
        }
    }
}

impl PageBehaviour for TreePage {
    fn movable(&mut self, pack: &KnownPack, _ui: &Ui) -> Option<Movable<'_>> {
        let length = self.rows(pack).len();

        Some(Movable::List {
            selected: &mut self.cursor,
            length,
        })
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

    fn move_its_own_way(&mut self, movement: Movement) -> Option<PageRequest> {
        let Movement::Wheel(rows) = movement else {
            self.follows_cursor = true;
            return None;
        };
        self.scroll = self.scroll.max(1).saturating_add_signed(rows);
        self.follows_cursor = false;

        Some(PageRequest::Nothing)
    }

    fn panel_shows(&self) -> PanelShows {
        PanelShows::EntryUnderCursor
    }

    fn value_menu_anchor(&self) -> Option<ClickTarget> {
        Some(ClickTarget::Row(self.cursor))
    }
}
