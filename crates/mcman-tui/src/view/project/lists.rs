use mcman_ops::editing::PageRelease;
use ratatui::{
    layout::Rect,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{bases_of, App, ProjectFocus},
    hits::Target,
    icons::IconSet,
    markdown::{self, Bases, Block},
    view::{bold, project::runs_on},
};

const SIDE_BY_SIDE_FROM: u16 = 76;
const LIST_COLUMNS: u16 = 40;
const LIST_COLUMNS_WITH_LOADERS: u16 = 52;
const MOST_ROWS_ABOVE_THE_CHANGELOG: u16 = 8;

fn draw_rows(frame: &mut Frame, area: Rect, app: &mut App, rows: Vec<Line<'static>>) {
    let Some(view) = app.project() else {
        return;
    };
    let selected = view.version;
    let is_focused = app.project_focus(view) == ProjectFocus::Body;
    let first = (selected + 1).saturating_sub(usize::from(area.height));

    for (index, line) in rows.into_iter().enumerate().skip(first) {
        let y = area.y + (index - first) as u16;
        if y >= area.bottom() {
            break;
        }
        let place = Rect::new(area.x, y, area.width, 1);
        let hovered = app.pointer.is_some_and(|pointer| place.contains(pointer));
        let style = match (index == selected, hovered) {
            (true, _) if is_focused => app.colors.selected,
            (true, _) => bold(),
            (_, true) => app.colors.hover,
            _ => Default::default(),
        };
        app.hits.add(place, Target::Item(index));
        frame.render_widget(line.style(style), place);
    }
}

fn release_row(
    app: &App,
    release: &PageRelease,
    held: Option<&str>,
    number_width: usize,
) -> Line<'static> {
    let number = &release.dated.release.version_number;
    let is_held =
        held.is_some_and(|held| held == number || held == release.dated.release.version_id);
    let marker = match (is_held, app.icons()) {
        (true, IconSet::Plain) => "*",
        (true, _) => "●",
        (false, _) => " ",
    };
    let channel = match release.dated.channel {
        "release" => String::new(),
        channel => format!(" {channel}"),
    };
    let loaders = match app.is_browsing() {
        true => format!("  {}", release.loaders.join(", ")),
        false => String::new(),
    };

    Line::from(vec![
        Span::styled(format!(" {marker} "), app.colors.good),
        Span::raw(format!(
            "{number}{}  ",
            " ".repeat(number_width - number.width())
        )),
        Span::styled(
            format!("{}{channel}{loaders}", release.dated.date),
            app.colors.dim,
        ),
    ])
}

fn changelog(app: &App, text: &str, bases: &Bases, width: u16) -> Vec<Line<'static>> {
    markdown::blocks(text, bases, width, &app.colors)
        .into_iter()
        .map(|block| match block {
            Block::Text(line) => line,
            Block::Pictures(pictures) => {
                let words: Vec<String> = pictures.into_iter().map(|picture| picture.alt).collect();

                Line::styled(words.join(" "), app.colors.dim)
            }
        })
        .collect()
}

pub fn versions(frame: &mut Frame, area: Rect, app: &mut App) {
    let Some(view) = app.project() else {
        return;
    };
    let Some(page) = view.loaded() else {
        return;
    };
    let held = app
        .entry_shown(view)
        .and_then(|entry| app.version_held(&entry));
    let number_width = page
        .releases
        .iter()
        .map(|release| release.dated.release.version_number.width())
        .max()
        .unwrap_or(0);
    let rows: Vec<Line<'static>> = page
        .releases
        .iter()
        .map(|release| release_row(app, release, held.as_deref(), number_width))
        .collect();
    let widest = rows.iter().map(Line::width).max().unwrap_or(0) as u16 + 1;
    let (list, log) = if area.width >= SIDE_BY_SIDE_FROM {
        let columns = widest.min(match app.is_browsing() {
            true => LIST_COLUMNS_WITH_LOADERS,
            false => LIST_COLUMNS,
        });
        let log = Rect {
            x: area.x + columns + 2,
            width: area.width - columns - 2,
            ..area
        };

        (
            Rect {
                width: columns,
                ..area
            },
            log,
        )
    } else {
        let height = (rows.len() as u16)
            .min(MOST_ROWS_ABOVE_THE_CHANGELOG)
            .min(area.height);
        let log = Rect {
            y: area.y + (height + 1).min(area.height),
            height: area.height.saturating_sub(height + 1),
            ..area
        };

        (Rect { height, ..area }, log)
    };
    let release = page.releases.get(view.version);
    let text = release
        .map(|release| release.changelog.clone())
        .unwrap_or_default();
    let bases = bases_of(page);
    let mut lines = changelog(app, &text, &bases, log.width);
    let runs_on = release.filter(|_| app.is_browsing()).map(runs_on);
    if let Some(runs_on) = runs_on.filter(|words| !words.is_empty()) {
        lines.splice(
            0..0,
            [Line::styled(runs_on, app.colors.accent), Line::default()],
        );
    }
    draw_rows(frame, list, app, rows);
    if !log.is_empty() {
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), log);
    }
}
