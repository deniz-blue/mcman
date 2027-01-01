use mcman_edit::{Entry, EntryId, OnDisk};
use mcman_types::Side;
use ratatui::{layout::Rect, text::Line, Frame};

use super::{
    behaviour::{AfterReload, DrawFromTheApp, HasKeyTable, PageBehaviour},
    keys::{KeyTable, PageKey},
};
use crate::{
    app::{
        crumbs::{Crumb, Go},
        disk::readable_size,
        movement::Movable,
        pack::KnownPack,
        ui::Ui,
        App,
    },
    view::{
        bold,
        text::{field_line, problem_line, ScrolledText, TextScroll},
    },
};

pub struct DetailsPage {
    pub id: EntryId,
    pub scroll: TextScroll,
}

impl HasKeyTable for DetailsPage {
    const KEYS: KeyTable<Self> = KeyTable(&[PageKey::SCROLL, PageKey::BACK]);
}

impl DetailsPage {
    pub(crate) fn lines(entry: &Entry, pack: &KnownPack, ui: &Ui) -> Vec<Line<'static>> {
        let mut lines = vec![Line::styled(pack.looked_up.title(entry), bold())];
        lines.extend(
            pack.looked_up
                .problem_of(entry)
                .iter()
                .map(|problem| problem_line(ui, problem)),
        );
        let page = pack
            .looked_up
            .description(entry)
            .and_then(|description| description.page.clone());

        if let Some(page) = page {
            lines.push(field_line(ui, "page", page.as_str()));
        }
        if entry.problem.is_none() && !pack.document.side_choices().is_empty() {
            let side = Entry::effective_side(&pack.entries, &entry.id);
            lines.push(field_line(ui, "side", side.unwrap_or(Side::Both).name()));
        }
        for (label, value) in pack.details_of(entry) {
            lines.push(field_line(ui, label, &value));
        }
        if let Some(found) = &entry.on_disk {
            lines.push(field_line(
                ui,
                "on disk",
                &found.path().display().to_string(),
            ));
            if let OnDisk::File {
                size: Some(size), ..
            } = found
            {
                lines.push(match size {
                    Ok(size) => field_line(ui, "size", &readable_size(*size)),
                    Err(problem) => field_line(ui, "problem", problem),
                });
            }
        }
        let needed = pack.looked_up.needed_by(&pack.entries, entry);
        if !needed.is_empty() {
            lines.push(field_line(ui, "needed by", &needed.join(", ")));
        }

        lines
    }
}

impl PageBehaviour for DetailsPage {
    fn movable(&mut self, _pack: &KnownPack, _ui: &Ui) -> Option<Movable<'_>> {
        Some(Movable::Text(&mut self.scroll.row))
    }

    fn draw(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        pack: &KnownPack,
        ui: &mut Ui,
    ) -> Option<DrawFromTheApp> {
        let entry = Entry::find(&pack.entries, &self.id)?;
        let text = ScrolledText(Self::lines(entry, pack, ui));
        frame.render_stateful_widget(text, area, &mut self.scroll);
        ui.drawn.page_can_scroll = self.scroll.can_scroll;

        None
    }

    fn add_crumbs(&self, app: &App, depth: usize, crumbs: &mut Vec<Crumb>) {
        app.add_crumbs_down_to(&self.id, Go::Depth(depth), crumbs);
    }

    fn entry_it_is_about(&self) -> Option<&EntryId> {
        Some(&self.id)
    }

    fn after_a_reload(&mut self) -> AfterReload<'_> {
        AfterReload::Follows(&mut self.id)
    }
}
