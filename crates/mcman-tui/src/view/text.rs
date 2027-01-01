use ratatui::{
    buffer::Buffer,
    layout::{Margin, Rect},
    text::{Line, Span},
    widgets::{Paragraph, StatefulWidget, Widget, Wrap},
};

use crate::{app::ui::Ui, icons::Icon};

pub(crate) fn field_line(ui: &Ui, label: &str, value: &str) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{label:<11}"), ui.colors.dim),
        Span::raw(value.to_owned()),
    ])
}

pub(crate) fn last_scroll(text: &Paragraph, area: Rect) -> usize {
    text.line_count(area.width)
        .saturating_sub(usize::from(area.height))
}

#[derive(Clone, Copy, Default)]
pub struct TextScroll {
    pub row: u16,
    pub can_scroll: bool,
}

pub(crate) struct ScrolledText(pub Vec<Line<'static>>);

impl StatefulWidget for ScrolledText {
    type State = TextScroll;

    fn render(self, area: Rect, buf: &mut Buffer, scroll: &mut TextScroll) {
        let area = area.inner(Margin::new(1, 0));
        let text = Paragraph::new(self.0).wrap(Wrap { trim: false });
        let last = u16::try_from(last_scroll(&text, area)).unwrap_or(u16::MAX);
        scroll.row = scroll.row.min(last);
        scroll.can_scroll = last > 0;
        text.scroll((scroll.row, 0)).render(area, buf);
    }
}

pub(crate) fn problem_line(ui: &Ui, problem: &str) -> Line<'static> {
    let marked = ui.icons().before(Icon::Error, problem);

    Line::styled(marked, ui.colors.bad)
}
