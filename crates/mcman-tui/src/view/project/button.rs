use ratatui::{
    layout::Rect,
    text::Line,
    widgets::{Paragraph, Wrap},
    Frame,
};

use crate::{
    app::{App, PageAction, ProjectFocus},
    hits::Target,
    view::{controls::button, project::runs_on},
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
            format!("Download {}", release.dated.release.version_number),
            runs_on(release),
        ),
        _ => ("Add".to_owned(), String::new()),
    };
    let words = Paragraph::new(Line::styled(words, app.colors.dim)).wrap(Wrap { trim: true });
    let line = Rect { height: 1, ..area }.intersection(area);
    let target = Some(Target::PageAction);
    let width = button(frame, app, line, label, is_focused, target);
    let after_the_button = LEFT + width + GAP;
    let beside = Rect {
        x: area.x + after_the_button,
        width: area.width.saturating_sub(after_the_button + LEFT),
        ..area
    };
    let rows = u16::try_from(words.line_count(beside.width.max(1))).unwrap_or(1);
    let rows = rows.max(1).min(area.height);
    frame.render_widget(words, beside.intersection(area));

    rows
}
