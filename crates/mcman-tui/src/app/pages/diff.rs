use mcman_editing::save::SavePlan;
use ratatui::{
    crossterm::event::{KeyCode, KeyEvent},
    layout::Rect,
    Frame,
};

use super::{
    behaviour::{AfterReload, DrawFromTheApp, PageBehaviour, PageKeys},
    requests::PageRequest,
};
use crate::{
    app::{
        crumbs::{crumb, Crumb, Go},
        movement::Movable,
        pack::KnownPack,
        ui::Ui,
        App,
    },
    icons::Icon,
    view::{
        diff_page,
        footer::{scroll_hint, Hints},
    },
};

pub struct DiffPage {
    pub plan: SavePlan,
    pub scroll: u16,
}

impl PageKeys for DiffPage {
    fn press(&mut self, key: KeyEvent, _pack: &KnownPack, _ui: &mut Ui) -> Option<PageRequest> {
        match key.code {
            KeyCode::Char('y') => Some(PageRequest::ConfirmSave),
            KeyCode::Char('n') | KeyCode::Esc | KeyCode::Backspace => Some(PageRequest::Back),
            KeyCode::Home | KeyCode::End => Some(PageRequest::Nothing),
            _ => None,
        }
    }

    fn footer_hints(&self, app: &App, hints: &mut Hints) {
        hints.control("ctrl+s", "save", 's');
        hints.word("esc", "cancel", KeyCode::Esc);
        scroll_hint(app, hints);
    }
}

impl PageBehaviour for DiffPage {
    fn movable(&mut self, _pack: &KnownPack, _ui: &Ui) -> Option<Movable<'_>> {
        Some(Movable::Text(&mut self.scroll))
    }

    fn draw(
        &mut self,
        _frame: &mut Frame,
        _area: Rect,
        _pack: &KnownPack,
        _ui: &mut Ui,
    ) -> Option<DrawFromTheApp> {
        Some(diff_page::diff)
    }

    fn add_crumbs(&self, _app: &App, depth: usize, crumbs: &mut Vec<Crumb>) {
        crumbs.push(crumb(Icon::Save, "changes", Go::Depth(depth)));
    }

    fn after_a_reload(&mut self) -> AfterReload<'_> {
        AfterReload::Closes
    }

    fn close(self: Box<Self>) -> Option<PageRequest> {
        Some(PageRequest::in_app(|app| app.jobs.after_saving = None))
    }
}
