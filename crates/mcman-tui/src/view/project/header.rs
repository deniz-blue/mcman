use mcman_ops::editing::ProjectPage;
use ratatui::{
    layout::Rect,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};

use crate::{
    app::{App, ProjectView},
    icons::Icon,
    pictures::{Fill, PictureKey},
    view::{bold, project::picture, tree::side_letter},
};

const ICON_ROWS: u16 = 3;
const GAP: u16 = 2;
const MOST_AUTHORS: usize = 3;

pub fn count_of(count: u64) -> String {
    match count {
        0..1_000 => count.to_string(),
        1_000..1_000_000 => format!("{}k", count / 1_000),
        _ => format!("{:.1}M", count as f64 / 1_000_000.0),
    }
}

fn icon_columns(app: &App) -> u16 {
    let (width, height) = app.pictures.cell();

    (ICON_ROWS * height).div_ceil(width)
}

fn authors(page: &ProjectPage) -> Option<String> {
    let named = page.authors.iter().take(MOST_AUTHORS).cloned();
    let names = named.collect::<Vec<_>>().join(", ");

    match page.authors.len().saturating_sub(MOST_AUTHORS) {
        0 => (!names.is_empty()).then_some(names),
        more => Some(format!("{names} +{more}")),
    }
}

fn stats(app: &App, page: &ProjectPage) -> Line<'static> {
    let icons = app.icons();
    let downloads = page
        .downloads
        .map(|count| icons.before(Icon::Downloads, &count_of(count)));
    let follows = page
        .follows
        .map(|count| icons.before(Icon::Follows, &count_of(count)));
    let parts = [authors(page), downloads, follows];

    Line::styled(
        parts.into_iter().flatten().collect::<Vec<_>>().join("  "),
        app.colors.dim,
    )
}

fn installed(app: &App, view: &ProjectView) -> Option<Line<'static>> {
    view.loaded()?;
    let entry = app.entry_shown(view)?;
    let held = app
        .icons()
        .before(Icon::Done, &app.number_held(view, &entry));
    let mut spans = vec![Span::styled(held, app.colors.good)];
    spans.extend(side_letter(app, &entry));

    Some(Line::from(spans))
}

fn title(app: &App, view: &ProjectView) -> Line<'static> {
    let written = view.loaded().map_or(&view.title, |page| &page.title);
    let mut spans = vec![Span::styled(written.clone(), bold())];
    if view.page.is_none() {
        let waiting = format!("  {}", app.icons().icon(Icon::Busy));
        spans.push(Span::styled(waiting, app.colors.dim));
    }

    Line::from(spans)
}

fn wrapped(lines: Vec<Line<'static>>) -> Paragraph<'static> {
    Paragraph::new(lines).wrap(Wrap { trim: true })
}

fn draw_words(frame: &mut Frame, area: Rect, app: &App, view: &ProjectView) -> u16 {
    let badge = installed(app, view);
    let badge_width = badge.as_ref().map_or(0, |line| line.width() as u16);
    let title_width = match badge_width {
        0 => area.width,
        width => area.width.saturating_sub(width + GAP),
    };
    let heading = wrapped(vec![title(app, view)]);
    let heading_rows = heading.line_count(title_width.max(1)) as u16;
    let place = Rect {
        width: title_width,
        height: heading_rows.min(area.height),
        ..area
    };
    frame.render_widget(heading, place);
    if let Some(badge) = badge {
        let width = badge_width.min(area.width);
        let place = Rect::new(area.right() - width, area.y, width, 1).intersection(area);
        frame.render_widget(badge, place);
    }
    let Some(page) = view.loaded() else {
        return heading_rows;
    };
    let rest = wrapped(vec![Line::from(page.summary.clone()), stats(app, page)]);
    let rows = rest.line_count(area.width.max(1)) as u16;
    let place = Rect {
        y: area.y + heading_rows.min(area.height),
        height: area.height.saturating_sub(heading_rows),
        ..area
    };
    frame.render_widget(rest, place);

    heading_rows + rows
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) -> u16 {
    let Some(view) = app.project() else {
        return 0;
    };
    let url = view.loaded().and_then(|page| page.icon.clone());
    let columns = icon_columns(app);
    let key = url
        .filter(|_| app.pictures.are_shown())
        .map(|url| PictureKey {
            url,
            columns,
            rows: ICON_ROWS,
            fill: Fill::Grow,
        });
    let indent = match key {
        Some(_) => columns + GAP,
        None => 0,
    };
    let words = Rect {
        x: area.x + indent.min(area.width),
        width: area.width.saturating_sub(indent),
        ..area
    };
    let word_rows = draw_words(frame, words, app, view);
    let Some(key) = key else {
        return word_rows + 1;
    };
    app.pictures.want(&key);
    let place = Rect::new(area.x, area.y, columns, ICON_ROWS).intersection(area);
    picture::draw(frame, place, 0, app, &key, "");

    word_rows.max(ICON_ROWS) + 1
}
