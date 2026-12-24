use mcman_ops::editing::PageRelease;
use ratatui::{
    layout::{Margin, Rect},
    style::Style,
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
    view::{bold, project::runs_on, version_style},
};

const SIDE_BY_SIDE_FROM: u16 = 76;
const LIST_COLUMNS: u16 = 40;
const LIST_COLUMNS_WITH_LOADERS: u16 = 52;
const MOST_ROWS_ABOVE_THE_CHANGELOG: u16 = 8;

const MARKER_COLUMNS: usize = 3;

type ReleaseRow = Vec<Line<'static>>;

fn draw_rows(frame: &mut Frame, area: Rect, app: &mut App, rows: Vec<ReleaseRow>) {
    let Some(view) = app.project() else {
        return;
    };
    let selected = view.version;
    let is_focused = app.project_focus(view) == ProjectFocus::Body;
    let mut first = selected.min(rows.len().saturating_sub(1));
    let mut taken = rows.get(first).map_or(0, Vec::len);
    while first > 0 && taken + rows[first - 1].len() <= usize::from(area.height) {
        first -= 1;
        taken += rows[first].len();
    }
    let mut y = area.y;

    for (index, lines) in rows.into_iter().enumerate().skip(first) {
        if y >= area.bottom() {
            break;
        }
        let height = lines.len() as u16;
        let place = Rect::new(area.x, y, area.width, height).intersection(area);
        let hovered = app.pointer.is_some_and(|pointer| place.contains(pointer));
        let style = match (index == selected, hovered) {
            (true, _) if is_focused => app.colors.selected,
            (true, _) => bold(),
            (_, true) => app.colors.hover,
            _ => Default::default(),
        };
        app.hits.add(place, Target::Item(index));
        frame.render_widget(Paragraph::new(lines).style(style), place);
        y += height;
    }
}

fn release_tail(app: &App, release: &PageRelease) -> String {
    let channel = match release.dated.channel {
        "release" => String::new(),
        channel => format!(" {channel}"),
    };
    let loaders = match app.is_browsing() {
        true => format!("  {}", release.loaders.join(", ")),
        false => String::new(),
    };

    format!("{}{channel}{loaders}", release.dated.date)
}

fn release_row(
    app: &App,
    release: &PageRelease,
    held: Option<(&str, Style)>,
    number_width: usize,
    width: u16,
) -> ReleaseRow {
    let number = &release.dated.release.version_number;
    let held_style = held
        .filter(|(held, _)| *held == number || *held == release.dated.release.version_id)
        .map(|(_, style)| style);
    let marker = match (held_style, app.icons()) {
        (Some(_), IconSet::Plain) => "*",
        (Some(_), _) => "●",
        (None, _) => " ",
    };
    let number_style = held_style.unwrap_or_default();
    let tail = release_tail(app, release);
    let room = usize::from(width).saturating_sub(MARKER_COLUMNS + tail.width());
    let gap = match number_width + 2 <= room {
        true => 2,
        false => 1,
    };
    let marker = Span::styled(format!(" {marker} "), app.colors.good);
    let tail = Span::styled(tail, app.colors.dim);
    let number_column = number_width.min(room.saturating_sub(gap));
    if number.width() > number_column {
        let indent = Span::raw(" ".repeat(MARKER_COLUMNS));

        return vec![
            Line::from(vec![marker, Span::styled(number.clone(), number_style)]),
            Line::from(vec![indent, tail]),
        ];
    }
    let padding = " ".repeat(number_column - number.width() + gap);

    vec![Line::from(vec![
        marker,
        Span::styled(format!("{number}{padding}"), number_style),
        tail,
    ])]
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

pub fn versions(frame: &mut Frame, area: Rect, app: &mut App, changelog_margin: u16) {
    let Some(view) = app.project() else {
        return;
    };
    let Some(page) = view.loaded() else {
        return;
    };
    let held = app.entry_shown(view).and_then(|entry| {
        let version = app.version_held(&entry)?;

        Some((version, version_style(app, &entry)))
    });
    let number_width = page
        .releases
        .iter()
        .map(|release| release.dated.release.version_number.width())
        .max()
        .unwrap_or(0);
    let rows_within = |width: u16| -> Vec<ReleaseRow> {
        page.releases
            .iter()
            .map(|release| {
                let held = held
                    .as_ref()
                    .map(|(number, style)| (number.as_str(), *style));

                release_row(app, release, held, number_width, width)
            })
            .collect()
    };
    let is_side_by_side = area.width >= SIDE_BY_SIDE_FROM;
    let room = match (is_side_by_side, app.is_browsing()) {
        (true, true) => LIST_COLUMNS_WITH_LOADERS,
        (true, false) => LIST_COLUMNS,
        (false, _) => area.width,
    };
    let rows = rows_within(room);
    let widest = rows.iter().flatten().map(Line::width).max().unwrap_or(0) as u16 + 1;
    let (list, log) = if is_side_by_side {
        let columns = widest.min(room);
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
        let height = (rows.iter().map(Vec::len).sum::<usize>() as u16)
            .min(MOST_ROWS_ABOVE_THE_CHANGELOG)
            .min(area.height);
        let log = Rect {
            y: area.y + (height + 1).min(area.height),
            height: area.height.saturating_sub(height + 1),
            ..area
        };

        (Rect { height, ..area }, log)
    };
    let log = log.inner(Margin::new(changelog_margin, 0));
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
