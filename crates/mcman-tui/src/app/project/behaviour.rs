use mcman_edit::EntryId;
use mcman_editing::{
    addable::kind_label,
    project_page::{PageRequest, ProjectPage},
};
use ratatui::{crossterm::event::KeyEvent, layout::Rect, Frame};

use crate::{
    app::{
        crumbs::{crumb, Crumb, Go},
        movement::Movable,
        pack::KnownPack,
        pages::{
            AfterReload, DrawFromTheApp, PageBehaviour, PageKeys, PageRequest as Asked, PanelShows,
        },
        ui::Ui,
        App, ProjectView,
    },
    view::{
        footer::{project_hints, Hints},
        project,
    },
};

impl PageKeys for ProjectView {
    fn press(&mut self, key: KeyEvent, _pack: &KnownPack, ui: &mut Ui) -> Option<Asked> {
        ui.notice = None;

        Some(Asked::in_app(move |app| {
            app.on_project_key(key.code);
        }))
    }

    fn footer_hints(&self, app: &App, hints: &mut Hints) {
        project_hints(app, self, hints);
        hints.back();
    }
}

impl PageBehaviour for ProjectView {
    fn movable(&mut self, _pack: &KnownPack, _ui: &Ui) -> Option<Movable<'_>> {
        self.movable_part()
    }

    fn draw(
        &mut self,
        _frame: &mut Frame,
        _area: Rect,
        _pack: &KnownPack,
        _ui: &mut Ui,
    ) -> Option<DrawFromTheApp> {
        Some(project::draw)
    }

    fn add_crumbs(&self, _app: &App, depth: usize, crumbs: &mut Vec<Crumb>) {
        let name = match self.opened_from {
            Some(_) => kind_label(self.request.source.kind()).to_owned(),
            None => self
                .loaded()
                .map_or(&self.title, |page| &page.project.title)
                .clone(),
        };
        crumbs.push(crumb(None, name, Go::Depth(depth)));
    }

    fn leaves_room_for_the_panel(&self, depth: usize) -> bool {
        depth > 0 && self.picks_a_version
    }

    fn panel_shows(&self) -> PanelShows {
        PanelShows::Versions
    }

    fn entry_it_is_about(&self) -> Option<&EntryId> {
        self.opened_from.as_ref()
    }

    fn take_in_project_page(
        &mut self,
        request: &PageRequest,
        page: &Result<Box<ProjectPage>, String>,
    ) {
        self.take_in(request, page);
    }

    fn after_a_reload(&mut self) -> AfterReload<'_> {
        self.opened_from
            .as_mut()
            .map_or(AfterReload::Stays, AfterReload::Follows)
    }

    fn close(self: Box<Self>) -> Option<Asked> {
        Some(Asked::in_app(move |app| {
            app.keep_the_closed_page(*self);
        }))
    }
}
