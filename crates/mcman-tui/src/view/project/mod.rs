mod about;
mod gallery;
mod header;
mod lists;
mod picture;

use ratatui::{layout::Rect, text::Line, widgets::Paragraph, Frame};

use crate::{
    app::{App, Tab},
    view::rule,
};

const WIDEST: u16 = 100;
const MARGIN: u16 = 1;

fn column(area: Rect) -> Rect {
    Rect {
        x: area.x + MARGIN.min(area.width),
        width: area.width.saturating_sub(MARGIN * 2).min(WIDEST),
        ..area
    }
}

pub(super) use header::count_of;

pub(crate) fn columns_of_the_body(frame_width: u16) -> u16 {
    column(Rect::new(0, 0, frame_width, 1)).width
}

fn below(area: Rect, rows: u16) -> Rect {
    let rows = rows.min(area.height);

    Rect {
        y: area.y + rows,
        height: area.height - rows,
        ..area
    }
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    let area = column(area);
    let area = Rect {
        height: area.height.saturating_sub(1),
        ..area
    };
    let Some(view) = app.project() else {
        return;
    };
    let (tab, is_enlarged) = (view.tab, view.is_enlarged);
    if is_enlarged && tab == Tab::Gallery {
        return gallery::draw(frame, area, app);
    }
    let used = header::draw(frame, area, app);
    let area = below(area, used);
    let Some(view) = app.project() else {
        return;
    };
    if let Some(Err(problem)) = &view.page {
        let problem = Line::styled(problem.clone(), app.colors.bad);
        return frame.render_widget(Paragraph::new(problem).wrap(Default::default()), area);
    }
    if view.loaded().is_none() {
        return;
    }
    let used = header::tabs(frame, area, app);
    let area = below(area, used);
    rule(
        frame,
        Rect {
            height: area.height.min(1),
            ..area
        },
        app,
    );
    let area = below(area, 2);

    match tab {
        Tab::About => about::draw(frame, area, app),
        Tab::Gallery => gallery::draw(frame, area, app),
        Tab::Versions => lists::versions(frame, area, app),
        Tab::Needs => lists::needs(frame, area, app),
    }
}
