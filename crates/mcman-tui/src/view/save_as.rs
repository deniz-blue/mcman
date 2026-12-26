use mcman_ops::convert::PACKS_THAT_CAN_BE_WRITTEN;
use ratatui::{
    layout::{Constraint, Layout, Margin, Rect},
    text::{Line, Span},
    widgets::Paragraph,
    Frame,
};

use crate::{
    app::{App, Page},
    icons::Icon,
    view::{bold, pages},
};

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    let colors = app.colors;
    let prompt_mark = format!("{} ", app.icons().icon(Icon::Prompt));
    let error_mark = app.icons().before(Icon::Error, "");
    let Page::SaveAs(page) = app.page() else {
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
    let scroll = page
        .input
        .visual_scroll(usize::from(typed.width).saturating_sub(1));
    frame.buffer_mut().set_style(field, colors.selected);
    frame.render_widget(
        Paragraph::new(page.input.value()).scroll((0, scroll as u16)),
        typed,
    );
    let cursor = page.input.visual_cursor().saturating_sub(scroll) as u16;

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
    frame.set_cursor_position((typed.x + cursor, typed.y));
    let drawn = pages::scrolled(frame, rest, lines, page.scroll);
    if let Some(Page::SaveAs(page)) = app.page_mut() {
        page.scroll = drawn.to;
    }
    app.page_can_scroll = drawn.can_scroll;
}
