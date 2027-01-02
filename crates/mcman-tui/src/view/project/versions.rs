use mcman_editing::providers::{ListedChannel, PublishedRelease};
use ratatui::{
    layout::{Margin, Rect},
    style::Style,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{App, ProjectFocus},
    hits::ClickTarget,
    markdown::{self, Bases, MarkdownBlock},
    view::{
        bold,
        project::runs_on,
        scrolled_rows::{ScrolledRows, Visible},
        version_style,
    },
};

const SIDE_BY_SIDE_FROM: u16 = 76;
const LIST_COLUMNS: u16 = 40;
const LIST_COLUMNS_WITH_LOADERS: u16 = 52;
const MOST_ROWS_ABOVE_THE_CHANGELOG: u16 = 8;

const MARKER_COLUMNS: usize = 3;

type ReleaseRow = Vec<Line<'static>>;

struct HeldVersion {
    written_as: String,
    style: Style,
}

struct VersionsAreas {
    list: Rect,
    changelog: Rect,
}

fn draw_rows(frame: &mut Frame, area: Rect, app: &mut App, rows: Vec<ReleaseRow>) {
    let Some(view) = app.project() else {
        return;
    };
    let selected = view.version;
    let is_focused = app.project_focus(view) == ProjectFocus::Body;
    let heights = rows.iter().map(|lines| lines.len() as u16);
    let scrolled = ScrolledRows::stacked(area, heights).showing_row(selected);

    for (index, lines) in rows.into_iter().enumerate() {
        let Some(Visible { place, .. }) = scrolled.visible_row(index) else {
            continue;
        };
        let style = if index == selected && !is_focused {
            bold()
        } else {
            app.ui
                .highlight_of(place, index == selected)
                .unwrap_or_default()
        };
        app.ui.drawn.hits.add(place, ClickTarget::Item(index));
        frame.render_widget(Paragraph::new(lines).style(style), place);
    }
}

fn release_tail(app: &App, release: &PublishedRelease) -> String {
    let channel = match &release.channel {
        None | Some(ListedChannel::Release) => String::new(),
        Some(channel) => format!(" {channel}"),
    };
    let loaders = if app.pack.is_browsing() {
        format!("  {}", release.loaders.join(", "))
    } else {
        String::new()
    };

    let date = release.date.as_deref().unwrap_or_default();

    format!("{date}{channel}{loaders}")
}

fn release_row(
    app: &App,
    release: &PublishedRelease,
    held: Option<&HeldVersion>,
    number_width: usize,
    width: u16,
) -> ReleaseRow {
    let number = &release.file.version_number;
    let held_style = held
        .filter(|held| release.file.is_written_as(&held.written_as))
        .map(|held| held.style);
    let marker = held_style.map_or(" ", |_| app.ui.icons().dot());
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

fn areas_of(area: Rect, rows: &[ReleaseRow], room: u16) -> VersionsAreas {
    if area.width >= SIDE_BY_SIDE_FROM {
        let widest = rows.iter().flatten().map(Line::width).max().unwrap_or(0) as u16 + 1;
        let columns = widest.min(room);
        let list = Rect {
            width: columns,
            ..area
        };
        let changelog = Rect {
            x: area.x + columns + 2,
            width: area.width - columns - 2,
            ..area
        };

        VersionsAreas { list, changelog }
    } else {
        let height = (rows.iter().map(Vec::len).sum::<usize>() as u16)
            .min(MOST_ROWS_ABOVE_THE_CHANGELOG)
            .min(area.height);
        let changelog = Rect {
            y: area.y + (height + 1).min(area.height),
            height: area.height.saturating_sub(height + 1),
            ..area
        };
        let list = Rect { height, ..area };

        VersionsAreas { list, changelog }
    }
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App, changelog_margin: u16) {
    let Some(view) = app.project() else {
        return;
    };
    let Some(page) = view.loaded() else {
        return;
    };
    let held = view.entry_shown(&app.pack).and_then(|entry| {
        Some(HeldVersion {
            written_as: app.pack.version_held(&entry)?,
            style: version_style(app, &entry),
        })
    });
    let number_width = page
        .releases
        .iter()
        .map(|release| release.file.version_number.width())
        .max()
        .unwrap_or(0);
    let rows_within = |width: u16| -> Vec<ReleaseRow> {
        page.releases
            .iter()
            .map(|release| release_row(app, release, held.as_ref(), number_width, width))
            .collect()
    };
    let is_side_by_side = area.width >= SIDE_BY_SIDE_FROM;
    let room = match (is_side_by_side, app.pack.is_browsing()) {
        (true, true) => LIST_COLUMNS_WITH_LOADERS,
        (true, false) => LIST_COLUMNS,
        (false, _) => area.width,
    };
    let rows = rows_within(room);
    let areas = areas_of(area, &rows, room);
    let log = areas.changelog.inner(Margin::new(changelog_margin, 0));
    let release = page.releases.get(view.version);
    let text = release
        .map(|release| release.changelog.clone())
        .unwrap_or_default();
    let bases = Bases::of(page);
    let mut lines = changelog(app, &text, &bases, log.width);
    let runs_on = release.filter(|_| app.pack.is_browsing()).map(runs_on);
    if let Some(runs_on) = runs_on.filter(|words| !words.is_empty()) {
        lines.splice(
            0..0,
            [Line::styled(runs_on, app.ui.colors.accent), Line::default()],
        );
    }
    draw_rows(frame, areas.list, app, rows);
    if !log.is_empty() {
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), log);
    }
}
