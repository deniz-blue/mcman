use ratatui::{layout::Rect, text::Line, Frame};

use crate::{
    app::{App, PlayView},
    icons::Icon,
    view::{
        after_icon, below, bold,
        play::{
            chooser::chooser_parts,
            drawing::draw_part,
            parts::{problem_rows, Part},
            session::session_parts,
        },
        scrolled_rows::ScrolledRows,
    },
};

mod changes;
mod chooser;
mod drawing;
mod parts;
mod session;

fn draw_title(frame: &mut Frame, area: Rect, app: &mut App) {
    let Some(entry) = app.play_target_entry() else {
        return;
    };
    let line = Line::from(after_icon(&app.ui, Icon::Target, &entry.name)).style(bold());
    let inside = Rect {
        x: area.x + 1,
        width: area.width.saturating_sub(2),
        height: 1,
        ..area
    };
    frame.render_widget(line, inside.intersection(area));
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App, has_title: bool) {
    let area = if has_title {
        draw_title(frame, area, app);
        below(area, 1)
    } else {
        area
    };
    let width = area.width.saturating_sub(2);
    let Some(page) = app.play_page() else {
        return;
    };
    let mut parts = match &page.view {
        PlayView::Listing => vec![Part::waiting()],
        PlayView::Unavailable(problem) => problem_rows(app, width, problem),
        PlayView::Choosing(chooser) => chooser_parts(app, chooser, width),
        PlayView::Playing(session) => session_parts(app, session, width),
    };
    if has_title && !matches!(page.view, PlayView::Choosing(_)) {
        parts.insert(0, Part::Gap);
    }

    let heights = parts.iter().map(|part| part.height(width));
    let mut scrolled = ScrolledRows::stacked(area, heights);
    if let Some(selected) = parts.iter().position(Part::holds_the_selection) {
        scrolled.keep_lines_in_view(scrolled.lines_of(selected), 0);
    }
    let Some(page) = app.play_page_mut() else {
        return;
    };
    page.scrolled_past_selection = scrolled.scroll_further(page.scrolled_past_selection);

    for (at, part) in parts.into_iter().enumerate() {
        if let Some(visible) = scrolled.visible_row(at) {
            draw_part(frame, area, app, part, visible);
        }
    }
}
