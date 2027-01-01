use mcman_edit::Entry;
use ratatui::{
    layout::{Margin, Rect},
    text::{Line, Span},
    widgets::Paragraph,
    Frame,
};

use crate::{
    app::{contents_summary, project_of, App, DetailsPage, Page},
    art,
    pictures::{Held, PictureKey},
    view::{
        after_icon, after_icons, below, bold, draw_full_page, entry_page, play, project,
        text::{ScrolledText, TextScroll},
        tree::addon_icon,
        tree::icon_and_name,
        tree::icons_of,
        wrapped,
    },
};

const ICON_ROWS: u16 = 4;
const GAP: u16 = 2;
const COLUMNS_KEPT_FOR_A_SUMMARY: u16 = 130;
const MOST_ROWS_KEPT_FOR_A_SUMMARY: u16 = 6;

fn rows_of(paragraph: &Paragraph, width: u16) -> u16 {
    u16::try_from(paragraph.line_count(width)).unwrap_or(u16::MAX)
}

fn title_line(app: &App, entry: &Entry) -> Line<'static> {
    if let Some(addon) = entry.addon() {
        let logo = addon_icon(addon.kind(), &entry.name, app.tree.is_open(entry));

        return Line::from(after_icon(&app.ui, logo, &app.pack.title(entry))).style(bold());
    }
    let (_, name) = icon_and_name(app, entry);

    Line::from(after_icons(&app.ui, icons_of(app, entry), &name)).style(bold())
}

enum HeaderIcon {
    BesideTheTitle,
    Awaited,
    Large(PictureKey),
}

fn header_icon(app: &App, entry: &Entry) -> HeaderIcon {
    if !app.ui.pictures.are_shown() || project_of(entry).is_none() {
        return HeaderIcon::BesideTheTitle;
    }
    let Some(description) = app.pack.description(entry) else {
        return if app.pack.is_being_described(entry) {
            HeaderIcon::Awaited
        } else {
            HeaderIcon::BesideTheTitle
        };
    };
    let cell = app.ui.pictures.cell();
    let key = description
        .icon
        .clone()
        .map(|url| PictureKey::in_the_panel(url, cell));
    match key {
        Some(key) if !matches!(app.ui.pictures.get(&key), Some(Held::Failed)) => {
            HeaderIcon::Large(key)
        }
        _ => HeaderIcon::BesideTheTitle,
    }
}

fn draw_large_icon(frame: &mut Frame, place: Rect, app: &mut App, key: &PictureKey) {
    if app.tree.has_cursor_settled() {
        app.ui.pictures.want(key);
    }
    if let Some(Held::Ready(picture)) = app.ui.pictures.get(key) {
        art::stamp_within(frame.buffer_mut(), place, picture);
    }
}

struct HeaderWords {
    title: Line<'static>,
    summary: Option<String>,
    downloads: Option<String>,
}

impl HeaderWords {
    fn of(app: &App, entry: &Entry, is_beside_an_icon: bool) -> Self {
        let description = app.pack.description(entry);
        let title = if is_beside_an_icon {
            Line::styled(app.pack.title(entry), bold())
        } else {
            title_line(app, entry)
        };
        let summary = description
            .and_then(|description| description.summary.as_deref())
            .map(str::to_owned)
            .or_else(|| contents_summary(entry));
        let downloads = description
            .and_then(|description| description.downloads)
            .map(|count| format!("{} downloads", project::count_of(count)));

        Self {
            title,
            summary,
            downloads,
        }
    }
}

fn header(frame: &mut Frame, area: Rect, app: &mut App, entry: &Entry) -> u16 {
    let icon = header_icon(app, entry);
    let has_room_for_an_icon = !matches!(icon, HeaderIcon::BesideTheTitle);
    let (cell_width, cell_height) = app.ui.pictures.cell();
    let icon_columns = (ICON_ROWS * cell_height).div_ceil(cell_width);
    let indent = if has_room_for_an_icon {
        icon_columns + GAP
    } else {
        0
    };
    let text = Rect {
        x: area.x + indent.min(area.width),
        width: area.width.saturating_sub(indent).max(1),
        ..area
    };
    let expects_words = project_of(entry).is_some()
        && (app.pack.description(entry).is_some() || app.pack.is_being_described(entry));
    let HeaderWords {
        title,
        summary,
        downloads,
    } = HeaderWords::of(app, entry, has_room_for_an_icon);

    let title = wrapped(title);
    let title_rows = rows_of(&title, text.width);
    let summary = summary.map(|words| wrapped(Line::styled(words, app.ui.colors.dim)));
    let summary_rows = summary
        .as_ref()
        .map_or(0, |summary| rows_of(summary, text.width));
    let kept_for_summary = if expects_words {
        COLUMNS_KEPT_FOR_A_SUMMARY
            .div_ceil(text.width)
            .min(MOST_ROWS_KEPT_FOR_A_SUMMARY)
    } else {
        0
    };
    let downloads_rows = u16::from(expects_words || downloads.is_some());
    let words_rows = title_rows + summary_rows.max(kept_for_summary) + downloads_rows;

    frame.render_widget(title, text.intersection(area));
    if let Some(summary) = summary {
        frame.render_widget(summary, below(text, title_rows));
    }
    if let Some(downloads) = downloads {
        let line = Line::from(Span::styled(downloads, app.ui.colors.dim));
        frame.render_widget(line, below(text, title_rows + summary_rows));
    }
    if let HeaderIcon::Large(key) = &icon {
        let place = Rect {
            width: icon_columns,
            height: ICON_ROWS,
            ..area
        };
        draw_large_icon(frame, place.intersection(area), app, key);
    }

    if has_room_for_an_icon {
        words_rows.max(ICON_ROWS)
    } else {
        words_rows
    }
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    if matches!(app.page(), Page::Play(_)) {
        return play::draw(frame, area, app, true);
    }
    let Some(entry) = app.entry_in_panel().filter(|_| app.naming().is_none()) else {
        return;
    };
    let inner = area.inner(Margin::new(1, 0));
    let used = header(frame, inner, app, &entry);
    let rest = below(area, used.saturating_add(1));

    match app.page() {
        Page::Tree | Page::AddMenu(_) | Page::Commands(_) | Page::Entry(_)
            if app.pack.has_its_own_page(&entry) =>
        {
            entry_page::draw_entry(frame, rest, app, &entry, true);
        }
        Page::Tree | Page::AddMenu(_) | Page::Commands(_) => {
            let lines = DetailsPage::lines(&entry, &app.pack, &app.ui);
            let text = ScrolledText(lines.into_iter().skip(1).collect());
            frame.render_stateful_widget(text, rest, &mut TextScroll::default());
        }
        Page::Project(_) => project::draw_versions_alone(frame, rest, app),
        Page::Details(_)
        | Page::Entry(_)
        | Page::Naming(_)
        | Page::Play(_)
        | Page::Pick(_)
        | Page::Preview(_)
        | Page::Add(_)
        | Page::Choose(_)
        | Page::Confirm(_)
        | Page::Destination(_)
        | Page::Diff { .. }
        | Page::Help(_)
        | Page::Settings(_)
        | Page::SettingChoice(_)
        | Page::Findings(_)
        | Page::SaveAs(_) => draw_full_page(frame, rest, app),
    }
}
