use ratatui::{
    layout::Rect,
    style::Modifier,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{App, PageAction, ProjectFocus},
    hits::Target,
    view::project::runs_on,
};

const LEFT: u16 = 1;
const GAP: u16 = 2;

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) -> u16 {
    let Some(view) = app.project() else {
        return 0;
    };
    let Some(action) = app.page_action(view) else {
        return 0;
    };
    let is_focused = app.project_focus(view) == ProjectFocus::Button;
    let release = app.release_to_download(view);
    let (label, words) = match (action, release) {
        (PageAction::Download, Some(release)) => (
            format!(" Download {} ", release.dated.release.version_number),
            runs_on(release),
        ),
        _ => (" Add ".to_owned(), String::new()),
    };
    let words = Paragraph::new(Line::styled(words, app.colors.dim)).wrap(Wrap { trim: true });
    let width = (label.width() as u16).min(area.width.saturating_sub(LEFT * 2));
    let button = Rect::new(area.x + LEFT, area.y, width, 1).intersection(area);
    let beside = Rect {
        x: button.right() + GAP,
        width: area.right().saturating_sub(button.right() + GAP + LEFT),
        ..area
    };
    let rows = u16::try_from(words.line_count(beside.width.max(1))).unwrap_or(1);
    let rows = rows.max(1).min(area.height);
    if is_focused {
        let band = Rect {
            height: rows,
            ..area
        };
        frame.buffer_mut().set_style(band, app.colors.selected);
    }
    let hovered = app.pointer.is_some_and(|pointer| button.contains(pointer));
    let style = match hovered {
        true => app.colors.button.add_modifier(Modifier::UNDERLINED),
        false => app.colors.button,
    };
    app.hits.add(button, Target::PageAction);
    frame.render_widget(Span::styled(label, style), button);
    frame.render_widget(words, beside.intersection(area));

    rows
}
