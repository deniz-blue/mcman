mod about;
mod button;
mod gallery;
mod header;
mod links;
mod picture;
mod tabs;
mod versions;

use mcman_editing::project_page::PageRelease;
use ratatui::{
    layout::Rect,
    text::Line,
    widgets::{Paragraph, Wrap},
    Frame,
};

use crate::{
    app::{App, ProjectView, Tab},
    view::below,
};

const WIDEST: u16 = 100;
const MARGIN: u16 = 1;

fn inside_margins(area: Rect) -> Rect {
    Rect {
        x: area.x + MARGIN.min(area.width),
        width: area.width.saturating_sub(MARGIN * 2),
        ..area
    }
}

fn readable_part_of(area: Rect) -> Rect {
    let area = inside_margins(area);

    Rect {
        width: area.width.min(WIDEST),
        ..area
    }
}

fn runs_on(release: &PageRelease) -> String {
    let minecraft = if release.minecraft.is_empty() {
        String::new()
    } else {
        format!("Minecraft {}", release.minecraft.join(", "))
    };
    let words = [minecraft, release.loaders.join(", ")];
    let words: Vec<String> = words.into_iter().filter(|word| !word.is_empty()).collect();

    words.join("   ")
}

pub(crate) fn columns_of_the_body(frame_width: u16) -> u16 {
    readable_part_of(Rect::new(0, 0, frame_width, 1)).width
}

fn status_of(app: &App, view: &ProjectView) -> Option<Line<'static>> {
    match &view.page {
        None if view.waits_to_be_opened => None,
        None => Some(Line::styled("⏳", app.ui.colors.dim)),
        Some(Err(problem)) => Some(Line::styled(problem.clone(), app.ui.colors.bad)),
        Some(Ok(_)) => None,
    }
}

fn draw_tab(frame: &mut Frame, area: Rect, app: &mut App) {
    let Some(tab) = app.project().map(|view| view.tab) else {
        return;
    };
    match tab {
        Tab::About => about::draw(frame, area, app),
        Tab::Versions => versions::draw(frame, area, app, 0),
        Tab::Gallery => gallery::draw(frame, area, app),
        Tab::Links => links::draw(frame, area, app),
    }
}

pub fn draw_versions_alone(frame: &mut Frame, area: Rect, app: &mut App) {
    let area = Rect {
        height: area.height.saturating_sub(1),
        ..area
    };
    let Some(view) = app.project() else {
        return;
    };
    let status = status_of(app, view).or_else(|| {
        let none = Line::styled("no versions", app.ui.colors.dim);

        (view.count_in(Tab::Versions) == 0).then_some(none)
    });
    match status {
        Some(status) => {
            let status = Paragraph::new(status).wrap(Wrap { trim: true });
            frame.render_widget(status, readable_part_of(area));
        }
        None => versions::draw(frame, area, app, MARGIN),
    }
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    let area = Rect {
        height: area.height.saturating_sub(1),
        ..area
    };
    let used = header::draw(frame, inside_margins(area), app);
    let area = below(area, used + 1);
    let Some(view) = app.project() else {
        return;
    };
    if let Some(status) = status_of(app, view) {
        let status = Paragraph::new(status).wrap(Wrap { trim: true });

        return frame.render_widget(status, readable_part_of(area));
    }
    if view.loaded().is_none() {
        return;
    }
    let used = button::draw(frame, area, app);
    let area = below(area, used + u16::from(used > 0));
    let Some(view) = app.project() else {
        return;
    };
    let strip = tabs::strip(app, view);
    let used = strip.rows(area.width);
    frame.render_stateful_widget(strip, area, &mut app.ui);
    draw_tab(frame, readable_part_of(below(area, used + 1)), app);
}
