use mcman_ops::editing::ProjectPage;
use ratatui::{
    text::Line,
    widgets::{Paragraph, Wrap},
};

use crate::{
    app::{App, ProjectView},
    icons::Icon,
    pictures::{Fill, PictureKey},
    view::bold,
};

pub const ICON_ROWS: u16 = 3;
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

pub fn words(app: &App, view: &ProjectView) -> Paragraph<'static> {
    let lines = match view.loaded() {
        Some(page) => vec![
            Line::styled(page.title.clone(), bold()),
            Line::from(page.summary.clone()),
            stats(app, page),
        ],
        None => vec![Line::styled(view.title.clone(), bold())],
    };

    Paragraph::new(lines).wrap(Wrap { trim: true })
}

pub fn icon(app: &App, view: &ProjectView) -> Option<PictureKey> {
    let url = view.loaded()?.icon.clone()?;
    let (width, height) = app.pictures.cell();

    app.pictures.are_shown().then(|| PictureKey {
        url,
        columns: (ICON_ROWS * height).div_ceil(width),
        rows: ICON_ROWS,
        fill: Fill::Grow,
    })
}
