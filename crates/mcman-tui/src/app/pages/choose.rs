use ratatui::{crossterm::event::KeyEvent, layout::Rect, Frame};

use super::{
    behaviour::{DrawFromTheApp, PageBehaviour, PageKeys},
    requests::PageRequest,
    Results,
};
use crate::{
    app::{
        crumbs::{crumb, Crumb, Go},
        movement::Movable,
        pack::KnownPack,
        ui::Ui,
        App,
    },
    view::{
        footer::{result_hints, Hints},
        results,
    },
};

pub struct ChoosePage {
    pub title: String,
    pub results: Results,
}

impl PageKeys for ChoosePage {
    fn press(&mut self, key: KeyEvent, _pack: &KnownPack, _ui: &mut Ui) -> Option<PageRequest> {
        Some(PageRequest::in_app(move |app| app.on_choose_key(key)))
    }

    fn footer_hints(&self, app: &App, hints: &mut Hints) {
        result_hints(app, self.results.current(), hints);
        hints.back();
    }
}

impl PageBehaviour for ChoosePage {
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
        Some(results::choose)
    }

    fn add_crumbs(&self, _app: &App, depth: usize, crumbs: &mut Vec<Crumb>) {
        crumbs.push(crumb(None, self.title.clone(), Go::Depth(depth)));
    }

    fn choose_selected_row(&mut self, _pack: &KnownPack, _ui: &mut Ui) -> Option<PageRequest> {
        Some(PageRequest::in_app(|app| app.open_result(false)))
    }

    fn rows_per_notch(&self) -> isize {
        1
    }

    fn rows_of_a_jump(&self, rows_on_screen: usize) -> usize {
        rows_on_screen / 2
    }
}
