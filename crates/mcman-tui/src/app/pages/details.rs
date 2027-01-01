use mcman_edit::{Entry, EntryId, OnDisk};
use mcman_types::Side;
use ratatui::{layout::Rect, text::Line, Frame};

use super::keys::{KeyTable, PageKey};
use crate::{
    app::{disk::readable_size, pack::KnownPack, ui::Ui},
    view::{
        bold,
        text::{field_line, problem_line, ScrolledText, TextScroll},
    },
};

pub struct DetailsPage {
    pub id: EntryId,
    pub scroll: TextScroll,
}

impl DetailsPage {
    pub(crate) const KEYS: KeyTable<Self> = KeyTable(&[PageKey::SCROLL, PageKey::BACK]);

    pub(crate) fn draw(&mut self, frame: &mut Frame, area: Rect, pack: &KnownPack, ui: &mut Ui) {
        let Some(entry) = Entry::find(&pack.entries, &self.id) else {
            return;
        };
        let text = ScrolledText(Self::lines(entry, pack, ui));
        frame.render_stateful_widget(text, area, &mut self.scroll);
        ui.page_can_scroll = self.scroll.can_scroll;
    }

    pub(crate) fn lines(entry: &Entry, pack: &KnownPack, ui: &Ui) -> Vec<Line<'static>> {
        let mut lines = vec![Line::styled(pack.title(entry), bold())];
        lines.extend(
            pack.problem_of(entry)
                .iter()
                .map(|problem| problem_line(ui, problem)),
        );
        let page = pack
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
        let needed = pack.needed_by(entry);
        if !needed.is_empty() {
            lines.push(field_line(ui, "needed by", &needed.join(", ")));
        }

        lines
    }
}
