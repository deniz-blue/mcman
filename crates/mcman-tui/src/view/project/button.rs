use ratatui::{
    layout::Rect,
    text::Line,
    widgets::{Paragraph, Wrap},
    Frame,
};

use crate::{
    app::{App, PageAction, ProjectFocus},
    hits::ClickTarget,
    view::{
        controls::{button, ButtonFace},
        project::runs_on,
    },
};

const LEFT: u16 = 1;
const GAP: u16 = 2;

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) -> u16 {
    let Some(view) = app.project() else {
        return 0;
    };
    let Some(action) = app.pack.page_action(view) else {
        return why_not(frame, area, app);
    };
    let is_focused = app.project_focus(view) == ProjectFocus::Button;
    let release = view.release_to_download();
    let (label, words) = match (action, release) {
        (PageAction::Download, Some(release)) => (
            format!("Download {}", release.dated.release.version_number),
            runs_on(release),
        ),
        _ => ("Add".to_owned(), String::new()),
    };
    let words = Paragraph::new(Line::styled(words, app.ui.colors.dim)).wrap(Wrap { trim: true });
    let line = Rect { height: 1, ..area }.intersection(area);
    let target = Some(ClickTarget::PageAction);
    let face = ButtonFace {
        is_selected: is_focused,
        ..label.into()
    };
    let width = button(frame, &mut app.ui, line, face, target);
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

fn why_not(frame: &mut Frame, area: Rect, app: &App) -> u16 {
    let refused = app
        .project()
        .and_then(|view| view.found.as_ref())
        .filter(|found| !found.can_be_added && !app.pack.is_browsing());
    let Some(found) = refused else {
        return 0;
    };
    let line = Rect {
        x: area.x + LEFT,
        width: area.width.saturating_sub(LEFT),
        height: 1,
        ..area
    };
    frame.render_widget(
        Line::styled(found.note.clone(), app.ui.colors.dim),
        line.intersection(area),
    );

    1
}
