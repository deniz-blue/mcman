use ratatui::{layout::Rect, Frame};

use super::{
    behaviour::{DrawFromTheApp, HasKeyTable, PageBehaviour},
    keys::{KeyTable, PageKey, ALT_ENTER, ENTER},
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
    view::results::{self, can_be_added_at_once, opening_verb},
};

pub struct ChoosePage {
    pub title: String,
    pub results: Results,
}

impl HasKeyTable for ChoosePage {
    const KEYS: KeyTable<Self> = KeyTable(&[
        PageKey {
            shortcuts: ENTER,
            words: |page, _, _| page.results.current().map(opening_verb),
            run: Some(|_, _, _| PageRequest::OpenResult {
                is_without_asking: false,
            }),
        },
        PageKey {
            shortcuts: ALT_ENTER,
            words: |page, pack, _| {
                let found = page.results.current()?;

                can_be_added_at_once(found, pack).then_some("add")
            },
            run: Some(|_, _, _| PageRequest::OpenResult {
                is_without_asking: true,
            }),
        },
        PageKey::BACK,
    ]);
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
        Some(PageRequest::OpenResult {
            is_without_asking: false,
        })
    }

    fn rows_per_notch(&self) -> isize {
        1
    }

    fn rows_of_a_jump(&self, rows_on_screen: usize) -> usize {
        rows_on_screen / 2
    }
}
