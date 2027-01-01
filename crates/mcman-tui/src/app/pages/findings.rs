use mcman_check::{finding::Severity, summary::CheckSummary};
use ratatui::{
    layout::Rect,
    text::{Line, Span},
    Frame,
};

use super::{
    behaviour::{DrawFromTheApp, HasKeyTable, PageBehaviour},
    keys::{KeyTable, PageKey},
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
        bold,
        text::{ScrolledText, TextScroll},
    },
};

pub struct FindingsPage {
    pub summary: CheckSummary,
    pub scroll: TextScroll,
}

impl HasKeyTable for FindingsPage {
    const KEYS: KeyTable<Self> = KeyTable(&[PageKey::SCROLL, PageKey::BACK]);
}

impl FindingsPage {
    fn lines(&self, ui: &Ui) -> Vec<Line<'static>> {
        let mut lines = Vec::new();
        for group in &self.summary.groups {
            lines.push(Line::styled(group.targets.join(", "), bold()));
            for (severity, finding) in &group.findings {
                let style = match severity {
                    Severity::Error => ui.colors.bad,
                    Severity::Warning => ui.colors.accent,
                };
                lines.push(Line::from(vec![
                    Span::styled(format!("  {:<9}", severity.name()), style),
                    Span::raw(finding.clone()),
                ]));
            }
            lines.push(Line::default());
        }
        lines.push(Line::styled(self.summary.counts(), ui.colors.dim));

        lines
    }
}

impl PageBehaviour for FindingsPage {
    fn movable(&mut self, _pack: &KnownPack, _ui: &Ui) -> Option<Movable<'_>> {
        Some(Movable::Text(&mut self.scroll.row))
    }

    fn draw(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        _pack: &KnownPack,
        ui: &mut Ui,
    ) -> Option<DrawFromTheApp> {
        let text = ScrolledText(self.lines(ui));
        frame.render_stateful_widget(text, area, &mut self.scroll);
        ui.drawn.page_can_scroll = self.scroll.can_scroll;

        None
    }

    fn add_crumbs(&self, _app: &App, depth: usize, crumbs: &mut Vec<Crumb>) {
        crumbs.push(crumb(Icon::Run, "check", Go::Depth(depth)));
    }
}
