use mcman_check::{finding::Severity, summary::CheckSummary};
use ratatui::{
    layout::Rect,
    text::{Line, Span},
    Frame,
};

use super::keys::{KeyTable, PageKey};
use crate::{
    app::ui::Ui,
    view::{
        bold,
        text::{ScrolledText, TextScroll},
    },
};

pub struct FindingsPage {
    pub summary: CheckSummary,
    pub scroll: TextScroll,
}

impl FindingsPage {
    pub(crate) const KEYS: KeyTable<Self> = KeyTable(&[PageKey::SCROLL, PageKey::BACK]);

    pub(crate) fn draw(&mut self, frame: &mut Frame, area: Rect, ui: &mut Ui) {
        let text = ScrolledText(self.lines(ui));
        frame.render_stateful_widget(text, area, &mut self.scroll);
        ui.page_can_scroll = self.scroll.can_scroll;
    }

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
