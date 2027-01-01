use ratatui::{
    layout::{Margin, Rect},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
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

pub(crate) struct Scrolled {
    pub(crate) to: u16,
    pub(crate) can_scroll: bool,
}

pub(crate) fn scrolled(
    frame: &mut Frame,
    area: Rect,
    lines: Vec<Line<'static>>,
    scroll: u16,
) -> Scrolled {
    let area = area.inner(Margin::new(1, 0));
    let text = Paragraph::new(lines).wrap(Wrap { trim: false });
    let last = u16::try_from(last_scroll(&text, area)).unwrap_or(u16::MAX);
    let to = scroll.min(last);
    frame.render_widget(text.scroll((to, 0)), area);

    Scrolled {
        to,
        can_scroll: last > 0,
    }
}

pub(crate) fn problem_line(ui: &Ui, problem: &str) -> Line<'static> {
    let marked = ui.icons().before(Icon::Error, problem);

    Line::styled(marked, ui.colors.bad)
}
