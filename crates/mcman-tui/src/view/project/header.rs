use mcman_editing::providers::PublishedProject;
use ratatui::{
    layout::Rect,
    text::Line,
    widgets::{Paragraph, Wrap},
    Frame,
};

use crate::{
    app::{App, ProjectView},
    icons::Icon,
    pictures::PictureKey,
    view::{bold, project::picture, shortened_count, wrapped_rows},
};

const ICON_ROWS: u16 = 3;
const GAP: u16 = 2;
const MOST_AUTHORS: usize = 3;

fn authors(project: &PublishedProject) -> Option<String> {
    let shown = project.authors.iter().take(MOST_AUTHORS).cloned();
    let names = shown.collect::<Vec<_>>().join(", ");

    match project.authors.len().saturating_sub(MOST_AUTHORS) {
        0 => (!names.is_empty()).then_some(names),
        more => Some(format!("{names} +{more}")),
    }
}

fn stats(app: &App, project: &PublishedProject) -> Line<'static> {
    let icons = app.ui.icons();
    let downloads = project
        .downloads
        .map(|count| icons.before(Icon::Downloads, &shortened_count(count)));
    let follows = project
        .follows
        .map(|count| icons.before(Icon::Follows, &shortened_count(count)));
    let parts = [authors(project), downloads, follows];

    Line::styled(
        parts.into_iter().flatten().collect::<Vec<_>>().join("  "),
        app.ui.colors.dim,
    )
}

fn words(app: &App, view: &ProjectView) -> Paragraph<'static> {
    let lines = if let Some(page) = view.loaded() {
        vec![
            Line::styled(page.project.title.clone(), bold()),
            Line::from(page.project.summary.clone()),
            stats(app, &page.project),
        ]
    } else {
        let found = view.found.as_ref().map(|found| &found.project);
        let summary = found.map(|found| Line::from(found.summary.clone()));
        let downloads = found.and_then(|found| found.downloads).map(|count| {
            app.ui
                .icons()
                .before(Icon::Downloads, &shortened_count(count))
        });
        let downloads = downloads.map(|words| Line::styled(words, app.ui.colors.dim));
        let title = Line::styled(view.title.clone(), bold());

        [Some(title), summary, downloads]
            .into_iter()
            .flatten()
            .collect()
    };

    Paragraph::new(lines).wrap(Wrap { trim: true })
}

fn icon(app: &App, view: &ProjectView) -> Option<PictureKey> {
    let url = match view.loaded() {
        Some(page) => page.project.icon.clone(),
        None => view.found.as_ref()?.project.icon.clone(),
    }?;
    let cell = app.ui.pictures.cell();

    app.ui
        .pictures
        .are_shown()
        .then(|| PictureKey::square(url, ICON_ROWS, cell))
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) -> u16 {
    let Some(view) = app.project() else {
        return 0;
    };
    let words = words(app, view);
    let icon = icon(app, view);
    let indent = icon.as_ref().map_or(0, |key| key.columns + GAP);
    let width = area.width.saturating_sub(indent).max(1);
    let word_rows = wrapped_rows(&words, width);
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
    app.ui.pictures.want(&key);
    let place = Rect {
        width: key.columns,
        height: ICON_ROWS,
        ..area
    };
    picture::draw(frame, place.intersection(area), app, &key, "");

    word_rows.max(ICON_ROWS)
}
