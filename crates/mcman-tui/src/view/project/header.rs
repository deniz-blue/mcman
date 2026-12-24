use mcman_ops::editing::ProjectPage;
use ratatui::{
    layout::Rect,
    text::Line,
    widgets::{Paragraph, Wrap},
    Frame,
};

use crate::{
    app::{App, ProjectView},
    icons::Icon,
    pictures::{Fill, PictureKey},
    view::{bold, project::picture},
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

fn words(app: &App, view: &ProjectView) -> Paragraph<'static> {
    let lines = match view.loaded() {
        Some(page) => vec![
            Line::styled(page.title.clone(), bold()),
            Line::from(page.summary.clone()),
            stats(app, page),
        ],
        None => {
            let found = view.found.as_ref();
            let summary = found.map(|found| Line::from(found.description.clone()));
            let downloads = found
                .and_then(|found| found.downloads)
                .map(|count| app.icons().before(Icon::Downloads, &count_of(count)));
            let downloads = downloads.map(|words| Line::styled(words, app.colors.dim));
            let title = Line::styled(view.title.clone(), bold());

            [Some(title), summary, downloads]
                .into_iter()
                .flatten()
                .collect()
        }
    };

    Paragraph::new(lines).wrap(Wrap { trim: true })
}

fn icon(app: &App, view: &ProjectView) -> Option<PictureKey> {
    let url = match view.loaded() {
        Some(page) => page.icon.clone(),
        None => view.found.as_ref().and_then(|found| found.icon.clone()),
    }?;
    let (width, height) = app.pictures.cell();

    app.pictures.are_shown().then(|| PictureKey {
        url,
        columns: (ICON_ROWS * height).div_ceil(width),
        rows: ICON_ROWS,
        fill: Fill::Grow,
    })
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) -> u16 {
    let Some(view) = app.project() else {
        return 0;
    };
    let words = words(app, view);
    let icon = icon(app, view);
    let indent = icon.as_ref().map_or(0, |key| key.columns + GAP);
    let width = area.width.saturating_sub(indent).max(1);
    let word_rows = u16::try_from(words.line_count(width)).unwrap_or(u16::MAX);
    let place = Rect {
        x: area.x + indent,
        width,
        height: word_rows.min(area.height),
        ..area
    };
    frame.render_widget(words, place.intersection(area));
    let Some(key) = icon else {
        return word_rows;
    };
    app.pictures.want(&key);
    let place = Rect {
        width: key.columns,
        height: ICON_ROWS,
        ..area
    };
    picture::draw(frame, place.intersection(area), 0, app, &key, "");

    word_rows.max(ICON_ROWS)
}
