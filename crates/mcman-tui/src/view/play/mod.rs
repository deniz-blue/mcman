use ratatui::{layout::Rect, text::Line, Frame};

use crate::{
    app::{App, PlayView},
    icons::Icon,
    view::{
        after_icon, below, bold, column,
        play::{
            chooser::chooser_parts,
            parts::{draw_part, height_of, holds_the_selection, problem_rows, Part},
            session::session_parts,
        },
    },
};

mod changes;
mod chooser;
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

    let heights: Vec<u16> = parts.iter().map(|part| height_of(part, width)).collect();
    let selected_ends_at = parts
        .iter()
        .zip(&heights)
        .scan(0u16, |y, (part, height)| {
            *y = y.saturating_add(*height);
            Some((holds_the_selection(part), *y))
        })
        .find_map(|(is_selected, end)| is_selected.then_some(end))
        .unwrap_or(0);
    let follows_selection = selected_ends_at.saturating_sub(area.height);
    let total = heights
        .iter()
        .fold(0u16, |total, height| total.saturating_add(*height));
    let furthest = total.saturating_sub(area.height);
    let Some(page) = app.play_page_mut() else {
        return;
    };
    page.scrolled_past_selection = page
        .scrolled_past_selection
        .min(furthest.saturating_sub(follows_selection));
    let scroll = follows_selection + page.scrolled_past_selection;
    let mut y = 0u16;

    for (part, height) in parts.into_iter().zip(heights) {
        let block = Rect {
            x: 0,
            y,
            width: area.width,
            height,
        };
        if let Some(visible) = column::visible_part(area, block, scroll) {
            draw_part(frame, area, app, part, visible);
        }
        y = y.saturating_add(height);
    }
}
