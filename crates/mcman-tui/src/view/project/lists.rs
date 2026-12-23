use mcman_ops::editing::{Need, PageRelease, SourceKind};
use ratatui::{
    layout::Rect,
    style::Modifier,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{bases_of, App, Needed},
    hits::Target,
    icons::{Icon, IconSet},
    markdown::{self, Bases, Block},
};

const SIDE_BY_SIDE_FROM: u16 = 76;
const LIST_COLUMNS: u16 = 40;
const MOST_ROWS_ABOVE_THE_CHANGELOG: u16 = 8;

fn draw_rows(frame: &mut Frame, area: Rect, app: &mut App, rows: Vec<Line<'static>>) {
    let Some(view) = app.project() else {
        return;
    };
    let selected = view.selected;
    let first = (selected + 1).saturating_sub(usize::from(area.height));

    for (index, line) in rows.into_iter().enumerate().skip(first) {
        let y = area.y + (index - first) as u16;
        if y >= area.bottom() {
            break;
        }
        let place = Rect::new(area.x, y, area.width, 1);
        let hovered = app.pointer.is_some_and(|pointer| place.contains(pointer));
        let style = match (index == selected, hovered) {
            (true, _) => app.colors.selected,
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

    Line::from(vec![
        Span::styled(format!(" {marker} "), app.colors.good),
        Span::raw(format!(
            "{number}{}  ",
            " ".repeat(number_width - number.width())
        )),
        Span::styled(format!("{}{channel}", release.dated.date), app.colors.dim),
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
        let columns = widest.min(LIST_COLUMNS);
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
    let text = page
        .releases
        .get(view.selected)
        .map(|release| release.changelog.clone())
        .unwrap_or_default();
    let bases = bases_of(page);
    let lines = changelog(app, &text, &bases, log.width);
    draw_rows(frame, list, app, rows);
    if !log.is_empty() {
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), log);
    }
}

fn needed_row(app: &App, source: SourceKind, needed: &Needed) -> Line<'static> {
    let icons = app.icons();
    let (name, note, is_there) = match needed {
        Needed::Dependency(dependency) => {
            let note = match dependency.need {
                Need::Required => "required",
                Need::Optional => "optional",
                Need::Incompatible => "does not work with it",
                Need::Included => "included",
            };
            let is_there = app.has_project_of(source, &dependency.project);

            (dependency.title.clone(), note, is_there)
        }
        Needed::NeededBy(_, name) => (name.clone(), "needs this", true),
    };
    let marker = match is_there {
        true => icons.icon(Icon::Done),
        false => "  ",
    };
    let name_style = match is_there {
        true => ratatui::style::Style::new(),
        false => ratatui::style::Style::new().add_modifier(Modifier::BOLD),
    };

    Line::from(vec![
        Span::raw(format!(" {marker} ")),
        Span::styled(name, name_style),
        Span::styled(format!("  {note}"), app.colors.dim),
    ])
}

pub fn needs(frame: &mut Frame, area: Rect, app: &mut App) {
    let Some(view) = app.project() else {
        return;
    };
    let source = view.request.source;
    let rows = app
        .needed(view)
        .iter()
        .map(|needed| needed_row(app, source, needed))
        .collect();
    draw_rows(frame, area, app, rows);
}
