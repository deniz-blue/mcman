use ratatui::{
    layout::Rect,
    style::Style,
    text::Line,
    widgets::{Paragraph, Wrap},
    Frame,
};

use crate::{
    app::{pages::DiffPage, replies::lines_about, App, Page},
    diff::{self, LineKind},
    view::{bold, text::last_scroll},
};

pub fn diff(frame: &mut Frame, area: Rect, app: &mut App) {
    let root = app.pack.root().to_owned();
    let colors = app.ui.colors;
    let Some(Page::Diff(shown)) = app.page_mut() else {
        return;
    };
    let DiffPage { plan, scroll } = shown.as_mut();
    let mut lines: Vec<(LineKind, String)> = plan
        .lock_problem
        .iter()
        .flat_map(|problem| {
            let about = lines_about(problem, usize::MAX);
            about.into_iter().chain([String::new()])
        })
        .map(|line| (LineKind::Removed, line))
        .collect();
    lines.extend(diff::lines(&plan.changes, &root));
    let width = usize::from(area.width);
    let text: Vec<Line> = lines
        .into_iter()
        .flat_map(|(kind, line)| {
            let style = match kind {
                LineKind::File => bold(),
                LineKind::Hunk | LineKind::Removed => colors.dim,
                LineKind::Added => colors.good,
                LineKind::Same => Style::new(),
            };

            diff::rows_repeating_marker(&line, width)
                .into_iter()
                .map(move |row| Line::styled(row, style))
        })
        .collect();

    let text = Paragraph::new(text).wrap(Wrap { trim: false });
    let last = last_scroll(&text, area);
    *scroll = (*scroll).min(u16::try_from(last).unwrap_or(u16::MAX));
    let from = *scroll;
    app.ui.drawn.page_can_scroll = last > 0;

    frame.render_widget(text.scroll((from, 0)), area);
}
