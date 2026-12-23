mod about;
mod gallery;
mod header;
mod links;
mod lists;
mod overview;
mod picture;

use mcman_ops::editing::PageRelease;
use ratatui::{
    layout::Rect,
    text::Line,
    widgets::{Paragraph, Wrap},
    Frame,
};

use crate::app::{App, Section};

const WIDEST: u16 = 100;
const MARGIN: u16 = 1;

fn inside_margins(area: Rect) -> Rect {
    Rect {
        x: area.x + MARGIN.min(area.width),
        width: area.width.saturating_sub(MARGIN * 2),
        ..area
    }
}

fn column(area: Rect) -> Rect {
    let area = inside_margins(area);

    Rect {
        width: area.width.min(WIDEST),
        ..area
    }
}

pub(super) use header::count_of;

fn runs_on(release: &PageRelease) -> String {
    let minecraft = match release.minecraft.is_empty() {
        true => String::new(),
        false => format!("Minecraft {}", release.minecraft.join(", ")),
    };
    let words = [minecraft, release.loaders.join(", ")];
    let words: Vec<String> = words.into_iter().filter(|word| !word.is_empty()).collect();

    words.join("   ")
}

pub(crate) fn columns_of_the_body(frame_width: u16) -> u16 {
    column(Rect::new(0, 0, frame_width, 1)).width
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    let area = Rect {
        height: area.height.saturating_sub(1),
        ..area
    };
    let (full, area) = (inside_margins(area), column(area));
    let Some(view) = app.project() else {
        return;
    };
    if view.section == Section::Overview {
        return overview::draw(frame, full, area, app);
    }
    let waiting = match &view.page {
        None => Some(Line::styled("⏳", app.colors.dim)),
        Some(Err(problem)) => Some(Line::styled(problem.clone(), app.colors.bad)),
        Some(Ok(_)) => None,
    };
    if let Some(waiting) = waiting {
        let waiting = Paragraph::new(waiting).wrap(Wrap { trim: true });

        return frame.render_widget(waiting, area);
    }
    match view.section {
        Section::Overview => {}
        Section::Versions => lists::versions(frame, area, app),
        Section::Gallery => gallery::draw(frame, area, app),
        Section::Links => links::draw(frame, area, app),
    }
}
