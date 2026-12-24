use mcman_edit::Entry;
use ratatui::{
    layout::{Margin, Rect},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};

use crate::{
    app::{contents_summary, project_of, App, Page},
    art,
    pictures::{Held, PictureKey},
    view::{
        after_icon, below, bold, draw_full_page, entry_page, pages, project, tree::addon_icon,
        tree::icon_and_name,
    },
};

const ICON_ROWS: u16 = 4;
const GAP: u16 = 2;
const COLUMNS_KEPT_FOR_A_SUMMARY: u16 = 130;
const MOST_ROWS_KEPT_FOR_A_SUMMARY: u16 = 6;

fn rows_of(paragraph: &Paragraph, width: u16) -> u16 {
    u16::try_from(paragraph.line_count(width)).unwrap_or(u16::MAX)
}

fn wrapped(line: Line<'static>) -> Paragraph<'static> {
    Paragraph::new(line).wrap(Wrap { trim: true })
}

fn title_line(app: &App, entry: &Entry) -> Line<'static> {
    if entry.addon.is_some() {
        let logo = entry
            .addon_kind()
            .map(|kind| addon_icon(kind, &entry.name, app.is_open(entry)));
        if let Some(logo) = logo {
            return Line::from(after_icon(app, logo, &app.title(entry))).style(bold());
        }
    }
    let (icon, name) = icon_and_name(app, entry);

    Line::from(after_icon(app, icon, &name)).style(bold())
}

fn draw_big_icon(frame: &mut Frame, place: Rect, app: &mut App, key: Option<PictureKey>) {
    if let Some(key) = key {
        if app.has_cursor_settled() {
            app.pictures.want(&key);
        }
        if let Some(Held::Ready(picture)) = app.pictures.get(&key) {
            return art::stamp_within(frame, place, picture);
        }
    }
    let inner = usize::from(place.width.saturating_sub(2));
    let side = format!("│{}│", " ".repeat(inner));
    let empty = [
        format!("╭{}╮", "─".repeat(inner)),
        side.clone(),
        side,
        format!("╰{}╯", "─".repeat(inner)),
    ];
    let empty: Vec<Line> = empty.into_iter().map(Line::from).collect();
    frame.render_widget(Paragraph::new(empty).style(app.colors.dim), place);
}

fn header(frame: &mut Frame, area: Rect, app: &mut App, entry: &Entry) -> u16 {
    let may_be_looked_up = project_of(entry).is_some();
    let has_a_big_icon = may_be_looked_up && app.pictures.are_shown();
    let (cell_width, cell_height) = app.pictures.cell();
    let icon_columns = (ICON_ROWS * cell_height).div_ceil(cell_width);
    let indent = match has_a_big_icon {
        true => icon_columns + GAP,
        false => 0,
    };
    let text = Rect {
        x: area.x + indent.min(area.width),
        width: area.width.saturating_sub(indent).max(1),
        ..area
    };
    let description = app.description(entry);
    let title = match has_a_big_icon {
        true => Line::styled(app.title(entry), bold()),
        false => title_line(app, entry),
    };
    let summary = description
        .and_then(|description| description.summary())
        .map(str::to_owned)
        .or_else(|| contents_summary(entry));
    let downloads = description
        .and_then(|description| description.downloads())
        .map(|count| format!("{} downloads", project::count_of(count)));
    let url = description
        .and_then(|description| description.icon())
        .map(str::to_owned);

    let title = wrapped(title);
    let title_rows = rows_of(&title, text.width);
    let summary = summary.map(|words| wrapped(Line::styled(words, app.colors.dim)));
    let summary_rows = summary
        .as_ref()
        .map_or(0, |summary| rows_of(summary, text.width));
    let kept_for_summary = match may_be_looked_up {
        true => COLUMNS_KEPT_FOR_A_SUMMARY
            .div_ceil(text.width)
            .min(MOST_ROWS_KEPT_FOR_A_SUMMARY),
        false => 0,
    };
    let downloads_rows = u16::from(may_be_looked_up || downloads.is_some());
    let words_rows = title_rows + summary_rows.max(kept_for_summary) + downloads_rows;

    frame.render_widget(title, text.intersection(area));
    if let Some(summary) = summary {
        frame.render_widget(summary, below(text, title_rows));
    }
    if let Some(downloads) = downloads {
        let line = Line::from(Span::styled(downloads, app.colors.dim));
        frame.render_widget(line, below(text, title_rows + summary_rows));
    }
    if !has_a_big_icon {
        return words_rows;
    }
    let place = Rect {
        width: icon_columns,
        height: ICON_ROWS,
        ..area
    };
    let key = url.map(|url| PictureKey::in_the_panel(url, (cell_width, cell_height)));
    draw_big_icon(frame, place.intersection(area), app, key);

    words_rows.max(ICON_ROWS)
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    if let Page::Project(_) = app.page() {
        return project::draw(frame, area, app);
    }
    let Some(entry) = app.entry_in_panel() else {
        return;
    };
    let inner = area.inner(Margin::new(1, 0));
    let used = header(frame, inner, app, &entry);
    let rest = below(area, used.saturating_add(1));

    match app.page() {
        Page::Tree | Page::Entry(_) if app.has_its_own_page(&entry) => {
            let selected = app.entry_page().map(|page| page.selected);
            entry_page::draw_entry(frame, rest, app, &entry, selected);
        }
        Page::Tree => pages::details_without_title(frame, rest, app, &entry),
        _ => draw_full_page(frame, rest, app),
    }
}
