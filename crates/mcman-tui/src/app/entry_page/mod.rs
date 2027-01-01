mod inside;
mod keys;
mod reached;
mod rows;

use mcman_edit::{Entry, EntryField, EntryId, FieldKind};
use mcman_editing::describe::DescriptionKey;
use tui_input::Input;

pub(crate) use inside::contents_summary;
pub(crate) use keys::OVERWRITE_PROPERTY;
use ratatui::{crossterm::event::KeyEvent, layout::Rect, Frame};
pub(crate) use reached::entries_by_id;
pub(crate) use rows::{version_is_picked_from_a_list, PageRow};

use crate::{
    app::{
        commands::{Screen, ENTRY_PAGE_FOOTER_COMMANDS},
        crumbs::{crumb, Crumb, Go},
        movement::{Movable, Movement},
        pack::{KnownPack, Lookup},
        pages::{AfterReload, DrawFromTheApp, PageBehaviour, PageKeys, PageRequest, PanelShows},
        ui::Ui,
        App, Page,
    },
    hits::ClickTarget,
    view::{
        entry_page,
        footer::{command_hints, Hints},
    },
    worker::WorkerRequest,
};

#[derive(Clone)]
pub struct Typing {
    pub field: String,
    pub kind: FieldKind,
    pub input: Input,
}

#[derive(Clone)]
pub struct EntryPage {
    pub id: EntryId,
    pub selected: usize,
    pub typing: Option<Typing>,
    pub scroll: u16,
}

impl App {
    pub(crate) fn open_entry(&mut self, id: EntryId) {
        self.open_page(Page::Entry(Box::new(EntryPage {
            id,
            selected: 0,
            typing: None,
            scroll: 0,
        })));
        self.describe_opened();
    }

    fn describe_opened(&mut self) {
        let Some(entry) = self.entry_on_page() else {
            return;
        };
        if self.pack.description(&entry).is_some() {
            return;
        }
        if let Some(addon) = entry.addon().cloned() {
            self.pack
                .lookups
                .insert(DescriptionKey::of(&addon), Lookup::OfTheOpened);
            self.ui
                .worker_requests
                .push(WorkerRequest::DescribeOpened(Box::new(addon)));
        }
    }

    pub(crate) fn entry_page(&self) -> Option<&EntryPage> {
        match self.page()? {
            Page::Entry(page) => Some(page),
            _ => None,
        }
    }

    pub(crate) fn entry_page_mut(&mut self) -> Option<&mut EntryPage> {
        match self.page_mut()? {
            Page::Entry(page) => Some(page),
            _ => None,
        }
    }

    pub(crate) fn entry_on_page(&self) -> Option<Entry> {
        self.pack.entry_by_id(&self.entry_page()?.id)
    }

    pub(crate) fn rename(&mut self, screen: Screen) {
        let Some(entry) = screen.entry(self) else {
            return;
        };
        let Some(field) = self.pack.name_field(&entry) else {
            return;
        };
        if matches!(screen, Screen::Tree) {
            self.open_entry(entry.id.clone());
        }
        self.select_page_row(
            &entry,
            |row| matches!(row, PageRow::Field(shown) if shown.name == field.name),
        );
        self.start_typing(field.name, field.kind, field.value);
    }

    pub(crate) fn select_page_row(&mut self, entry: &Entry, is_wanted: impl Fn(&PageRow) -> bool) {
        let rows = self.pack.selectable_rows_of_page(entry);
        if let Some(position) = rows.iter().position(is_wanted) {
            self.select(position);
        }
    }
}

impl KnownPack {
    pub(crate) fn name_field(&self, entry: &Entry) -> Option<EntryField> {
        if entry.is_an_addon() {
            return None;
        }
        let mut fields = self.document.fields(&entry.id);
        let argument = fields
            .iter()
            .position(|field| field.is_argument && field.kind == FieldKind::Text);
        let position = argument.or_else(|| fields.iter().position(|field| field.name == "name"))?;

        Some(fields.swap_remove(position))
    }

    pub(crate) fn entry_by_id(&self, id: &EntryId) -> Option<Entry> {
        if self.is_the_pack(id) {
            Some(self.top.clone())
        } else {
            Entry::find(&self.entries, id).cloned()
        }
    }
}

impl PageKeys for EntryPage {
    fn press(&mut self, key: KeyEvent, _pack: &KnownPack, ui: &mut Ui) -> Option<PageRequest> {
        ui.notice = None;
        let page = self.clone();

        Some(PageRequest::in_app(move |app| {
            app.on_entry_page_key(&page, key);
        }))
    }

    fn footer_hints(&self, app: &App, hints: &mut Hints) {
        if self.typing.is_some() {
            return hints.enter_and_esc("set", "cancel");
        }
        if let Some(entry) = app.pack.entry_by_id(&self.id) {
            let screen = Screen::EntryPage(&entry);
            command_hints(app, screen, &ENTRY_PAGE_FOOTER_COMMANDS, hints);
        }
        hints.back();
    }
}

impl PageBehaviour for EntryPage {
    fn movable(&mut self, pack: &KnownPack, _ui: &Ui) -> Option<Movable<'_>> {
        let length = pack
            .entry_by_id(&self.id)
            .map_or(0, |entry| pack.selectable_rows_of_page(&entry).len());

        Some(Movable::List {
            selected: &mut self.selected,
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
        Some(entry_page::draw)
    }

    fn add_crumbs(&self, app: &App, depth: usize, crumbs: &mut Vec<Crumb>) {
        let here = Go::Depth(depth);
        if app.pack.is_the_pack(&self.id) {
            crumbs.push(crumb(None, "info", here));
        } else {
            app.add_crumbs_down_to(&self.id, here, crumbs);
        }
    }

    fn text_input(&mut self) -> Option<&mut Input> {
        self.typing.as_mut().map(|typing| &mut typing.input)
    }

    fn move_its_own_way(&mut self, movement: Movement) -> Option<PageRequest> {
        let Movement::Step(by) = movement else {
            return None;
        };
        let page = self.clone();

        Some(PageRequest::in_app(move |app| {
            app.step_a_line_of_the_entry_page(&page, by);
        }))
    }

    fn leaves_room_for_the_panel(&self, _depth: usize) -> bool {
        true
    }

    fn panel_shows(&self) -> PanelShows {
        PanelShows::OpenedEntry
    }

    fn entry_for_the_panel(&self) -> Option<&EntryId> {
        Some(&self.id)
    }

    fn entry_it_is_about(&self) -> Option<&EntryId> {
        Some(&self.id)
    }

    fn value_menu_anchor(&self) -> Option<ClickTarget> {
        Some(ClickTarget::Item(self.selected))
    }

    fn after_a_reload(&mut self) -> AfterReload<'_> {
        AfterReload::Follows(&mut self.id)
    }
}
