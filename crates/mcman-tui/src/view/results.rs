use mcman_editing::find::{NextStep, SearchResult};
use mcman_model::addons::AddonKind;
use ratatui::{
    layout::Rect,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};

use crate::{
    app::{pack::KnownPack, ui::Ui, Results},
    hits::ClickTarget,
    icons::Icon,
    pictures::PictureKey,
    view::{
        list::{label_row::LabelRow, result_row::ResultRow, ItemList, ListPosition, ValueWords},
        shortened_count,
        thumbnail::Thumbnail,
        tree::addon_icon,
    },
};

pub(crate) fn source_icon(source: AddonKind) -> Icon {
    addon_icon(source, "", false)
}

pub(crate) fn opening_verb(found: &SearchResult) -> &'static str {
    match found.next_step {
        NextStep::Download(_) => "download",
        NextStep::Add(_) | NextStep::Open(_) | NextStep::Type(_) => "open",
    }
}

pub(crate) fn can_be_added_at_once(found: &SearchResult, pack: &KnownPack) -> bool {
    matches!(found.next_step, NextStep::Add(_)) && found.can_be_added && !pack.is_browsing()
}

pub(crate) fn downloads(ui: &Ui, found: &SearchResult) -> Option<String> {
    let downloads = found.project.downloads?;

    Some(
        ui.icons()
            .before(Icon::Downloads, &shortened_count(downloads)),
    )
}

fn thumbnail(found: &SearchResult) -> Thumbnail {
    match &found.project.icon {
        Some(url) => Thumbnail::Picture(PictureKey::thumbnail(url.clone())),
        None => Thumbnail::Empty,
    }
}

fn title_of(found: &SearchResult, ui: &Ui) -> Line<'static> {
    let mut spans = vec![Span::raw(found.project.title.clone())];
    let extras = [
        Some(found.note.clone()).filter(|note| !note.is_empty()),
        downloads(ui, found),
    ];
    for extra in extras.into_iter().flatten() {
        spans.push(Span::styled(format!("  {extra}"), ui.colors.dim));
    }

    Line::from(spans)
}

fn description_of(found: &SearchResult, ui: &Ui) -> Option<Line<'static>> {
    let description = found.project.summary.replace(['\r', '\n'], " ");

    (!description.is_empty()).then(|| Line::styled(description, ui.colors.dim))
}

pub(crate) struct ResultList<'a> {
    pub results: &'a Results,
    pub has_typed: bool,
    pub position: ListPosition,
}

impl ResultList<'_> {
    pub(crate) fn draw(self, frame: &mut Frame, area: Rect, pack: &KnownPack, ui: &mut Ui) {
        if let Some(message) = self.message(ui) {
            let message = Paragraph::new(message).wrap(Wrap { trim: false });
            let inset = Rect {
                x: area.x + 1,
                width: area.width.saturating_sub(2),
                ..area
            };
            return frame.render_widget(message, inset);
        }
        let list = self.rows(pack, ui).at(self.position);
        frame.render_stateful_widget(list, area, ui);
    }

    fn message(&self, ui: &Ui) -> Option<Line<'static>> {
        if let Some(problem) = &self.results.problem {
            let problem = ui.icons().before(Icon::Error, problem);

            return Some(Line::styled(problem, ui.colors.bad));
        }
        let is_nothing = self.results.found.is_empty() && !self.results.searching && self.has_typed;

        is_nothing.then(|| Line::styled("nothing found", ui.colors.dim))
    }

    fn rows(&self, pack: &KnownPack, ui: &Ui) -> ItemList {
        let has_thumbnails = ui.icon_painter().is_some()
            && ui.pictures.are_shown()
            && self
                .results
                .found
                .iter()
                .any(|found| found.project.icon.is_some());
        let found = self.results.found.iter().enumerate();

        if has_thumbnails {
            found
                .map(|(index, found)| self.result_row(index, found, pack, ui))
                .collect()
        } else {
            found
                .map(|(index, found)| self.label_row(index, found, pack, ui))
                .collect()
        }
    }

    fn result_row(
        &self,
        index: usize,
        found: &SearchResult,
        pack: &KnownPack,
        ui: &Ui,
    ) -> ResultRow {
        ResultRow {
            index,
            title: title_of(found, ui),
            thumbnail: thumbnail(found),
            value: self.value_of(index, found, pack, ui),
            description: description_of(found, ui),
        }
    }

    fn label_row(&self, index: usize, found: &SearchResult, pack: &KnownPack, ui: &Ui) -> LabelRow {
        let value = self.value_of(index, found, pack, ui);
        let row = LabelRow::new(index, title_of(found, ui)).with_value(value);

        match description_of(found, ui) {
            Some(description) => row.with_below(description, 1),
            None => row,
        }
    }

    fn value_of(
        &self,
        index: usize,
        found: &SearchResult,
        pack: &KnownPack,
        ui: &Ui,
    ) -> ValueWords {
        let icons = ui.icons();
        let words_only = |icon, style| ValueWords {
            words: Span::styled(icons.icon(icon), style).into(),
            on_click: None,
        };
        match &found.next_step {
            NextStep::Download(_) => words_only(Icon::Downloads, ui.colors.accent),
            NextStep::Add(addon) if can_be_added_at_once(found, pack) => {
                let is_in_the_pack = pack.is_in_the_pack(addon);
                let is_just_added = pack.added_while_searching.contains(addon);
                let (icon, style) = match (is_just_added, is_in_the_pack) {
                    (true, _) => (Icon::Done, ui.colors.good),
                    (false, true) => (Icon::Done, ui.colors.dim),
                    (false, false) => (Icon::Add, ui.colors.accent),
                };

                ValueWords {
                    words: Span::styled(format!(" {}", icons.icon(icon)), style).into(),
                    on_click: Some(ClickTarget::QuickAdd(index)),
                }
            }
            NextStep::Add(_) | NextStep::Open(_) | NextStep::Type(_) => {
                words_only(Icon::Next, ui.colors.dim)
            }
        }
    }
}
