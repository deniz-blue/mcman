use mcman_ops::convert::PACKS_THAT_CAN_BE_WRITTEN;
use ratatui::{
    layout::{Constraint, Layout, Margin, Rect},
    style::Style,
    text::{Line, Span},
    Frame,
};

use crate::{
    app::{App, Page},
    icons::Icon,
    view::{bold, text::ScrolledText, text_field},
};

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    let colors = app.ui.colors;
    let prompt_mark = format!("{} ", app.ui.icons().icon(Icon::Prompt));
    let error_mark = app.ui.icons().before(Icon::Error, "");
    let Some(Page::SaveAs(page)) = app.page() else {
        return;
    };
    let [title, field, rest] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Length(1),
        Constraint::Fill(1),
    ])
    .areas(area);
    let [title, field] = [title, field].map(|row| row.inner(Margin::new(1, 0)));
    let [prompt, typed] =
        Layout::horizontal([Constraint::Length(2), Constraint::Fill(1)]).areas(field);

    frame.render_widget(Line::styled("Save as", bold()), title);
    frame.render_widget(Span::styled(prompt_mark, colors.accent), prompt);
    frame.buffer_mut().set_style(field, colors.selected);
    let cursor = text_field(frame, typed, &page.input, Span::default(), Style::new());
    frame.set_cursor_position(cursor);

    let mut lines = vec![
        Line::default(),
        Line::styled(PACKS_THAT_CAN_BE_WRITTEN, colors.dim),
    ];
    if let Some(problem) = &page.problem {
        lines.push(Line::default());
        lines.push(Line::styled(format!("{error_mark}{problem}"), colors.bad));
    }
    if !page.left_behind.is_empty() {
        lines.push(Line::default());
        lines.push(Line::styled("Not carried over as it is", bold()));
        lines.extend(page.left_behind.iter().cloned().map(Line::raw));
    }
    let mut scroll = page.scroll;
    frame.render_stateful_widget(ScrolledText(lines), rest, &mut scroll);
    if let Some(Page::SaveAs(page)) = app.page_mut() {
        page.scroll = scroll;
    }
    app.ui.drawn.page_can_scroll = scroll.can_scroll;
}
