use std::collections::HashSet;

use mcman_edit::{Entry, EntryId, InsertionPoint, Item};
use mcman_model::manifest::Line;
use ratatui::{layout::Rect, Frame};
use tui_input::Input;

use crate::{
    app::{
        crumbs::Crumb,
        movement::{Movable, Movement},
        pack::KnownPack,
        pages::{DrawFromTheApp, PageBehaviour, PageRequest, PanelShows},
        ui::Ui,
        App, CursorRest,
    },
    hits::ClickTarget,
    rows::{below, EntryRow},
    view::tree_layout,
};

mod actions;
mod keys;

pub(crate) use keys::TreeKey;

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
            pack.looked_up.title(entry).to_lowercase().contains(&wanted)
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

    pub(crate) fn current<'a>(&self, pack: &'a KnownPack) -> Option<&'a Entry> {
        self.rows(pack).get(self.cursor).map(|row| row.entry)
    }

    pub(crate) fn first_entry_row(&self, pack: &KnownPack) -> usize {
        let rows = self.rows(pack);
        let is_setting = |entry: &Entry| {
            matches!(
                entry.item,
                Item::Pack | Item::Line(Line::Platform(_) | Line::Meta(_))
            )
        };

        rows.iter()
            .position(|row| !is_setting(row.entry))
            .unwrap_or(rows.len().saturating_sub(1).min(1))
    }

    pub(crate) fn anchor<'a>(&self, pack: &'a KnownPack) -> Option<&'a Entry> {
        let rows = self.rows(pack);
        let mut index = self.cursor;

        loop {
            let row = rows.get(index)?;
            if pack.is_the_pack(&row.entry.id) {
                return None;
            }
            if !row.entry.is_on_disk() {
                return Some(row.entry);
            }
            let parent = row.parent?;
            index = rows.iter().position(|row| row.entry.id == *parent)?;
        }
    }

    pub(crate) fn anchor_for_placing<'a>(&self, pack: &'a KnownPack) -> Option<&'a Entry> {
        let anchor = self.anchor(pack)?;

        Entry::lineage(&pack.entries, &anchor.id)?
            .into_iter()
            .find(|entry| matches!(entry.item, Item::Line(Line::Include(_))))
            .or(Some(anchor))
    }

    pub(crate) fn place_of_a_new_node<'a>(
        &self,
        pack: &'a KnownPack,
    ) -> (&'a Entry, InsertionPoint) {
        match self.anchor_for_placing(pack) {
            None => (&pack.top, InsertionPoint::InFolder("")),
            Some(entry)
                if entry.holds_entries() && !matches!(entry.item, Item::Line(Line::Include(_))) =>
            {
                (entry, InsertionPoint::Into(entry.id.clone()))
            }
            Some(entry) => {
                let above = Entry::lineage(&pack.entries, &entry.id).unwrap_or_default();
                let parent = above.iter().rev().nth(1).copied().unwrap_or(&pack.top);

                (parent, InsertionPoint::After(entry.id.clone()))
            }
        }
    }

    fn place_for(&self, pack: &KnownPack, held: &str) -> InsertionPoint {
        match self.anchor_for_placing(pack) {
            None => InsertionPoint::InFolder(""),
            Some(entry) => {
                if pack.document.takes(entry).contains(&held) {
                    InsertionPoint::Into(entry.id.clone())
                } else {
                    InsertionPoint::After(entry.id.clone())
                }
            }
        }
    }

    fn move_to(&mut self, row: usize) {
        self.cursor = row;
        self.follows_cursor = true;
    }

    fn step(&mut self, pack: &KnownPack, by: isize) {
        let last = self.rows(pack).len().saturating_sub(1);
        self.move_to(self.cursor.saturating_add_signed(by).min(last));
    }

    pub(crate) fn reveal(&mut self, pack: &KnownPack, id: &EntryId) {
        unfold_down_to(&pack.entries, id, &mut self.folded);

        let row = self.rows(pack).iter().position(|row| row.entry.id == *id);
        if let Some(row) = row {
            self.move_to(row);
        }
    }

    fn line_to_the_cursor(&self, pack: &KnownPack) -> Vec<EntryId> {
        let line = self
            .current(pack)
            .and_then(|entry| Entry::lineage(&pack.entries, &entry.id));

        line.into_iter()
            .flatten()
            .map(|entry| entry.id.clone())
            .collect()
    }

    pub(crate) fn folders_beside_the_cursor(&self, pack: &KnownPack) -> Vec<EntryId> {
        let line = self.line_to_the_cursor(pack);
        if line.is_empty() {
            return Vec::new();
        }
        let mut folders = pack.folders();
        folders.retain(|folder| !line.contains(folder));

        folders
    }

    fn move_to_the_nearest_of(&mut self, pack: &KnownPack, line: &[EntryId]) {
        let rows = self.rows(pack);
        let nearest = line
            .iter()
            .rev()
            .find_map(|id| rows.iter().position(|row| row.entry.id == *id));
        if let Some(row) = nearest {
            self.move_to(row);
        }
    }

    pub(crate) fn is_open(&self, entry: &Entry) -> bool {
        entry.holds_entries() && !self.folded.contains(&entry.id)
    }

    pub(crate) fn can_fold_any(&self, folders: &[EntryId]) -> bool {
        self.filter.value().is_empty() && folders.iter().any(|id| !self.folded.contains(id))
    }

    pub(crate) fn can_unfold_any(&self, folders: &[EntryId]) -> bool {
        self.filter.value().is_empty() && folders.iter().any(|id| self.folded.contains(id))
    }

    fn unfold_or_step_in(&mut self, pack: &KnownPack, has_panel: bool) -> PageRequest {
        let Some(entry) = self.current(pack) else {
            return PageRequest::Nothing;
        };
        if pack.is_the_pack(&entry.id) {
            self.step(pack, 1);
        } else if !entry.holds_entries() {
            if has_panel && pack.has_its_own_page(entry) {
                return PageRequest::OpenRow;
            }
        } else if !self.is_open(entry) {
            return PageRequest::SetOpen {
                id: entry.id.clone(),
                open: true,
            };
        } else if !entry.children.is_empty() {
            self.step(pack, 1);
        }

        PageRequest::Nothing
    }

    fn fold_or_step_out(&mut self, pack: &KnownPack) -> PageRequest {
        let rows = self.rows(pack);
        let Some(row) = rows.get(self.cursor) else {
            return PageRequest::Nothing;
        };
        if pack.is_the_pack(&row.entry.id) {
            return PageRequest::Nothing;
        }
        let id = row.entry.id.clone();
        let is_open = !row.entry.children.is_empty() && !self.folded.contains(&id);
        if is_open {
            return PageRequest::SetOpen { id, open: false };
        }
        let parent = row
            .parent
            .and_then(|parent| rows.iter().position(|row| row.entry.id == *parent));
        if let Some(parent) = parent {
            self.move_to(parent);
        }

        PageRequest::Nothing
    }

    pub(crate) fn toggle_fold(&self, pack: &KnownPack) -> PageRequest {
        match self.current(pack) {
            Some(entry) if pack.can_fold(entry) => PageRequest::SetOpen {
                id: entry.id.clone(),
                open: !self.is_open(entry),
            },
            Some(_) | None => PageRequest::Nothing,
        }
    }

    pub(crate) fn fold_or_open(&self, pack: &KnownPack) -> PageRequest {
        if self.current(pack).is_some_and(|entry| pack.can_fold(entry)) {
            self.toggle_fold(pack)
        } else {
            PageRequest::OpenRow
        }
    }

    pub(crate) fn toggle_mark(&mut self, pack: &KnownPack) {
        let Some(entry) = self.current(pack) else {
            return;
        };
        if !pack.document.actions(entry).remove {
            return;
        }
        let id = entry.id.clone();

        if !self.marks.remove(&id) {
            self.marks.insert(id);
        }
        self.step(pack, 1);
    }

    pub(crate) fn pick_up(&mut self, pack: &KnownPack) {
        match self.current(pack) {
            Some(entry) if pack.document.actions(entry).relocate => {
                self.held = Some(entry.id.clone());
                self.marks.clear();
            }
            _ => {}
        }
    }

    fn cancel(&mut self, pack: &KnownPack) {
        if self.held.take().is_none() && self.marks.is_empty() && !self.filter.value().is_empty() {
            self.clear_filter(pack);
        }
        self.marks.clear();
    }

    pub(crate) fn clear_filter(&mut self, pack: &KnownPack) {
        let current = self.current(pack).map(|entry| entry.id.clone());
        self.filter.reset();
        self.typing_filter = false;
        self.cursor = self.first_entry_row(pack);
        if let Some(id) = current {
            self.reveal(pack, &id);
        }
    }

    pub(crate) fn edit_the_filter(
        &mut self,
        pack: &KnownPack,
        edit: impl FnOnce(&mut Input) -> bool,
    ) {
        if edit(&mut self.filter) {
            self.cursor = self.first_entry_row(pack);
        }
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
