use mcman_edit::EntryId;
use ratatui::{crossterm::event::KeyEvent, layout::Rect, Frame};
use tui_input::Input;

use crate::{
    app::{
        crumbs::{crumb, Crumb, Go},
        movement::{Movable, Movement},
        pack::KnownPack,
        pages::{AfterReload, DrawFromTheApp, PageBehaviour, PageKeys, PageRequest},
        ui::Ui,
        App, PlayPage, PlayView,
    },
    view::{
        footer::{play_hints, Hints},
        play,
    },
};

impl PageKeys for PlayPage {
    fn press(&mut self, key: KeyEvent, _pack: &KnownPack, _ui: &mut Ui) -> Option<PageRequest> {
        Some(PageRequest::in_app(move |app| app.on_play_key(key)))
    }

    fn footer_hints(&self, app: &App, hints: &mut Hints) {
        play_hints(app, hints);
        hints.back();
    }
}

impl PageBehaviour for PlayPage {
    fn movable(&mut self, _pack: &KnownPack, _ui: &Ui) -> Option<Movable<'_>> {
        match &mut self.view {
            PlayView::Choosing(chooser) => {
                let length = chooser.selectable().len();

                Some(Movable::List {
                    selected: &mut chooser.selected,
                    length,
                })
            }
            PlayView::Playing(_) => None,
            PlayView::Listing | PlayView::Unavailable(_) => {
                Some(Movable::Text(&mut self.scrolled_past_selection))
            }
        }
    }

    fn draw(
        &mut self,
        _frame: &mut Frame,
        _area: Rect,
        _pack: &KnownPack,
        _ui: &mut Ui,
    ) -> Option<DrawFromTheApp> {
        Some(|frame, area, app| play::draw(frame, area, app, false))
    }

    fn add_crumbs(&self, app: &App, depth: usize, crumbs: &mut Vec<Crumb>) {
        if app.entry_page_under(depth).is_none() {
            app.add_crumbs_down_to(&self.entry, Go::Entry(self.entry.clone()), crumbs);
        }
        crumbs.push(crumb(None, "play", Go::Depth(depth)));
    }

    fn text_input(&mut self) -> Option<&mut Input> {
        match &mut self.view {
            PlayView::Choosing(chooser) => Some(&mut chooser.filter),
            PlayView::Listing | PlayView::Playing(_) | PlayView::Unavailable(_) => None,
        }
    }

    fn text_edited(&mut self) -> Option<PageRequest> {
        if let PlayView::Choosing(chooser) = &mut self.view {
            chooser.select_the_first_match();
        }

        None
    }

    fn move_its_own_way(&mut self, movement: Movement) -> Option<PageRequest> {
        let (Movement::Step(by) | Movement::Wheel(by), PlayView::Playing(_)) =
            (movement, &self.view)
        else {
            return None;
        };

        Some(PageRequest::in_app(move |app| {
            app.move_or_scroll_the_session(by);
        }))
    }

    fn rows_per_notch(&self) -> isize {
        1
    }

    fn leaves_room_for_the_panel(&self, _depth: usize) -> bool {
        true
    }

    fn entry_for_the_panel(&self) -> Option<&EntryId> {
        Some(&self.entry)
    }

    fn after_a_reload(&mut self) -> AfterReload<'_> {
        AfterReload::FollowsTarget {
            name: &self.target,
            entry: &mut self.entry,
        }
    }
}
