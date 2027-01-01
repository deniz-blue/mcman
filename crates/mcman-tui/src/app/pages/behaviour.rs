use mcman_edit::EntryId;
use mcman_editing::project_page::{PageRequest as ProjectPageRequest, ProjectPage};
use ratatui::{crossterm::event::KeyEvent, layout::Rect, Frame};
use tui_input::Input;

use super::{keys::KeyTable, requests::PageRequest};
use crate::{
    app::{
        crumbs::Crumb,
        mouse::WHEEL_ROWS,
        movement::{Movable, Movement},
        pack::KnownPack,
        ui::Ui,
        App,
    },
    hits::ClickTarget,
    view::{footer::Hints, popup::Anchor},
};

pub(crate) type DrawFromTheApp = fn(&mut Frame, Rect, &mut App);

pub(crate) struct Popup {
    pub place: fn(&App, Rect, Anchor) -> Rect,
    pub draw: DrawFromTheApp,
}

pub(crate) enum PanelShows {
    ThePage,
    EntryUnderCursor,
    OpenedEntry,
    Versions,
}

pub(crate) enum AfterReload<'page> {
    Stays,
    Closes,
    Follows(&'page mut EntryId),
    FollowsTarget {
        name: &'page str,
        entry: &'page mut EntryId,
    },
}

pub(crate) trait PageKeys {
    fn press(&mut self, key: KeyEvent, pack: &KnownPack, ui: &mut Ui) -> Option<PageRequest>;

    fn footer_hints(&self, app: &App, hints: &mut Hints);
}

pub(crate) trait HasKeyTable: Sized + 'static {
    const KEYS: KeyTable<Self>;
    const A_KEY_CLEARS_THE_NOTICE: bool = false;

    fn press_unlisted(&mut self, _key: KeyEvent, _pack: &KnownPack) -> Option<PageRequest> {
        None
    }
}

impl<Shown: HasKeyTable> PageKeys for Shown {
    fn press(&mut self, key: KeyEvent, pack: &KnownPack, ui: &mut Ui) -> Option<PageRequest> {
        if Self::A_KEY_CLEARS_THE_NOTICE {
            ui.notice = None;
        }

        Self::KEYS
            .press(self, key, pack, ui)
            .or_else(|| self.press_unlisted(key, pack))
    }

    fn footer_hints(&self, app: &App, hints: &mut Hints) {
        hints.listed(Self::KEYS.hints(self, &app.pack, &app.ui));
    }
}

pub(crate) trait PageBehaviour: PageKeys {
    fn movable(&mut self, pack: &KnownPack, ui: &Ui) -> Option<Movable<'_>>;

    fn draw(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        pack: &KnownPack,
        ui: &mut Ui,
    ) -> Option<DrawFromTheApp>;

    fn add_crumbs(&self, app: &App, depth: usize, crumbs: &mut Vec<Crumb>);

    fn text_input(&mut self) -> Option<&mut Input> {
        None
    }

    fn text_edited(&mut self) -> Option<PageRequest> {
        None
    }

    fn choose_selected_row(&mut self, _pack: &KnownPack, _ui: &mut Ui) -> Option<PageRequest> {
        None
    }

    fn move_its_own_way(&mut self, _movement: Movement) -> Option<PageRequest> {
        None
    }

    fn rows_per_notch(&self) -> isize {
        WHEEL_ROWS
    }

    fn rows_of_a_jump(&self, rows_on_screen: usize) -> usize {
        rows_on_screen
    }

    fn leaves_room_for_the_panel(&self, _depth: usize) -> bool {
        false
    }

    fn panel_shows(&self) -> PanelShows {
        PanelShows::ThePage
    }

    fn entry_for_the_panel(&self) -> Option<&EntryId> {
        None
    }

    fn entry_it_is_about(&self) -> Option<&EntryId> {
        None
    }

    fn popup(&self) -> Option<Popup> {
        None
    }

    fn value_menu_anchor(&self) -> Option<ClickTarget> {
        None
    }

    fn take_in_project_page(
        &mut self,
        _request: &ProjectPageRequest,
        _page: &Result<Box<ProjectPage>, String>,
    ) {
    }

    fn after_a_reload(&mut self) -> AfterReload<'_> {
        AfterReload::Stays
    }

    fn receive(&mut self) -> PageRequest {
        PageRequest::Nothing
    }

    fn close(self: Box<Self>) -> Option<PageRequest> {
        None
    }
}
