use mcman_editing::{project_page::PageRelease, releases::ListedChannel};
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
    hits::ClickTarget,
    icons::IconSet,
    markdown::{self, Bases, MarkdownBlock},
    view::{bold, column, project::runs_on, version_style},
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
    let heights: Vec<u16> = rows.iter().map(|lines| lines.len() as u16).collect();
    let places = column::places(area, &heights, selected);

    for (index, (lines, place)) in rows.into_iter().zip(places).enumerate() {
        let Some(place) = place else {
            continue;
        };
        let hovered = app
            .ui
            .mouse
            .at
            .is_some_and(|pointer| place.contains(pointer));
        let style = match (index == selected, hovered) {
            (true, _) if is_focused => app.ui.colors.selected,
            (true, _) => bold(),
            (_, true) => app.ui.colors.hover,
            _ => Style::default(),
        };
        app.ui.drawn.hits.add(place, ClickTarget::Item(index));
        frame.render_widget(Paragraph::new(lines).style(style), place);
    }
}

fn release_tail(app: &App, release: &PageRelease) -> String {
    let channel = match &release.dated.channel {
        ListedChannel::Release => String::new(),
        channel => format!(" {channel}"),
    };
    let loaders = if app.pack.is_browsing() {
        format!("  {}", release.loaders.join(", "))
    } else {
        String::new()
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
    let marker = match (held_style, app.ui.icons()) {
        (Some(_), IconSet::Plain) => "*",
        (Some(_), _) => "●",
        (None, _) => " ",
    };
    let number_style = held_style.unwrap_or_default();
    let tail = release_tail(app, release);
    let room = usize::from(width).saturating_sub(MARKER_COLUMNS + tail.width());
    let gap = if number_width + 2 <= room { 2 } else { 1 };
    let marker = Span::styled(format!(" {marker} "), app.ui.colors.good);
    let tail = Span::styled(tail, app.ui.colors.dim);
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
    markdown::blocks(text, bases, width, &app.ui.colors)
        .into_iter()
        .map(|block| match block {
            MarkdownBlock::Text(line) => line,
            MarkdownBlock::Pictures(pictures) => {
                let words: Vec<String> = pictures.into_iter().map(|picture| picture.alt).collect();

                Line::styled(words.join(" "), app.ui.colors.dim)
            }
        })
        .collect()
}

fn list_and_changelog(area: Rect, rows: &[ReleaseRow], room: u16) -> (Rect, Rect) {
    if area.width >= SIDE_BY_SIDE_FROM {
        let widest = rows.iter().flatten().map(Line::width).max().unwrap_or(0) as u16 + 1;
        let columns = widest.min(room);
        let list = Rect {
            width: columns,
            ..area
        };
        let log = Rect {
            x: area.x + columns + 2,
            width: area.width - columns - 2,
            ..area
        };

        (list, log)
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
    }
}

pub fn versions(frame: &mut Frame, area: Rect, app: &mut App, changelog_margin: u16) {
    let Some(view) = app.project() else {
        return;
    };
    let Some(page) = view.loaded() else {
        return;
    };
    let held = view.entry_shown(&app.pack).and_then(|entry| {
        let version = app.pack.looked_up.version_held(&entry)?;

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
    let room = match (is_side_by_side, app.pack.is_browsing()) {
        (true, true) => LIST_COLUMNS_WITH_LOADERS,
        (true, false) => LIST_COLUMNS,
        (false, _) => area.width,
    };
    let rows = rows_within(room);
    let (list, log) = list_and_changelog(area, &rows, room);
    let log = log.inner(Margin::new(changelog_margin, 0));
    let release = page.releases.get(view.version);
    let text = release
        .map(|release| release.changelog.clone())
        .unwrap_or_default();
    let bases = bases_of(page);
    let mut lines = changelog(app, &text, &bases, log.width);
    let runs_on = release.filter(|_| app.pack.is_browsing()).map(runs_on);
    if let Some(runs_on) = runs_on.filter(|words| !words.is_empty()) {
        lines.splice(
            0..0,
            [Line::styled(runs_on, app.ui.colors.accent), Line::default()],
        );
    }
    draw_rows(frame, list, app, rows);
    if !log.is_empty() {
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), log);
    }
}
