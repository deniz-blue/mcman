use mcman_editing::addable::kind_label;
use mcman_model::addons::AddonKind;
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::Style,
    text::{Line, Span},
    Frame,
};

use crate::{
    app::{pack::KnownPack, ui::Ui, AddFocus, AddPage},
    hits::ClickTarget,
    icons::{Icon, IconSet},
    view::{
        list::ListPosition,
        results::{source_icon, ResultList},
        rule,
        tab_strip::TabStrip,
        text_field,
    },
};

fn placeholder(source: AddonKind) -> &'static str {
    match source {
        AddonKind::Modrinth | AddonKind::CurseForge | AddonKind::Hangar | AddonKind::Spigot => {
            "a name, or paste a link"
        }
        AddonKind::GitHub => "owner/repository, words, or a link",
        AddonKind::Maven => "group:artifact, then a repository if not Maven Central",
        AddonKind::Download => "paste a link to a file",
        AddonKind::File | AddonKind::Folder => "a path from the pack's folder",
        AddonKind::PaperMc => "server jar",
        _ => "server or client",
    }
}

fn lists_popular_ones(source: AddonKind) -> bool {
    matches!(
        source,
        AddonKind::Modrinth | AddonKind::CurseForge | AddonKind::Hangar | AddonKind::Spigot
    )
}

fn source_label(icons: IconSet, source: AddonKind, is_short: bool) -> String {
    match (icons, is_short) {
        (IconSet::Plain, _) => kind_label(source).to_owned(),
        (_, true) => icons.icon(source_icon(source)).trim_end().to_owned(),
        (_, false) => icons.before(source_icon(source), kind_label(source)),
    }
}

pub(crate) struct SearchView<'a> {
    pub page: &'a AddPage,
    pub pack: &'a KnownPack,
    pub has_keys: bool,
}

impl SearchView<'_> {
    pub(crate) fn draw(self, frame: &mut Frame, body: Rect, ui: &mut Ui) {
        let page = self.page;
        let has_typed = !page.input.value().is_empty();
        let is_popular =
            !has_typed && lists_popular_ones(page.source()) && !page.results.found.is_empty();
        let strip = self
            .pack
            .is_browsing()
            .then(|| self.source_strip(ui, body.width));
        let strip_rows = strip.as_ref().map_or(0, |strip| strip.rows(body.width));
        let [sources, input, under, heading, found] = Layout::vertical([
            Constraint::Length(strip_rows),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(u16::from(is_popular)),
            Constraint::Fill(1),
        ])
        .areas(body);

        if let Some(strip) = strip {
            frame.render_stateful_widget(strip, sources, ui);
        }
        self.draw_input(frame, input, ui);
        rule(frame, under, ui);
        frame.render_widget(Line::styled(" popular", ui.colors.dim), heading);
        let position = if page.focused() == AddFocus::Results {
            ListPosition::Selected(page.results.selected)
        } else {
            ListPosition::ScrolledTo(page.results.selected)
        };
        let list = ResultList {
            results: &page.results,
            has_typed,
            position,
        };
        list.draw(frame, found, self.pack, ui);
    }

    fn source_strip(&self, ui: &Ui, width: u16) -> TabStrip {
        let page = self.page;
        let labels = |is_short_elsewhere: bool| -> TabStrip {
            let tabs = page.sources.iter().enumerate().map(|(index, source)| {
                let is_short = is_short_elsewhere && index != page.source;

                (
                    source_label(ui.icons(), *source, is_short),
                    ClickTarget::Source(index),
                )
            });

            TabStrip {
                tabs: tabs.collect(),
                chosen: page.source,
                is_focused: self.has_keys && page.focused() == AddFocus::Types,
            }
        };
        let full = labels(false);

        match full.rows(width) {
            1 => full,
            _ => labels(true),
        }
    }

    fn draw_input(&self, frame: &mut Frame, area: Rect, ui: &mut Ui) {
        let [prompt, typed, busy] = Layout::horizontal([
            Constraint::Length(3),
            Constraint::Fill(1),
            Constraint::Length(3),
        ])
        .areas(area);
        let is_focused = self.has_keys && self.page.focused() == AddFocus::Input;
        if is_focused {
            frame.buffer_mut().set_style(area, ui.colors.selected);
        }
        ui.drawn.hits.add(area, ClickTarget::Input);

        let sign = format!(" {} ", ui.icons().icon(Icon::Prompt));
        frame.render_widget(Span::styled(sign, ui.colors.accent), prompt);
        let hint = Span::styled(placeholder(self.page.source()), ui.colors.dim);
        let cursor = text_field(frame, typed, &self.page.input, hint, Style::new());
        if self.page.results.searching {
            let icon = ui.icons().icon(Icon::Busy);
            frame.render_widget(Span::styled(icon, ui.colors.dim), busy);
        }
        if is_focused {
            frame.set_cursor_position(cursor);
        }
    }
}
