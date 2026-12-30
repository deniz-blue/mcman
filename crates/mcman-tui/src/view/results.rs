use mcman_editing::{
    find::{NextStep, SearchResult},
    source_kind::SourceKind,
};
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::Style,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};

use crate::view::project::count_of;
use crate::{
    app::{AddFocus, AddPage, App, Page, Results},
    hits::ClickTarget,
    icons::{Icon, IconSet},
    pictures::PictureKey,
    view::{
        list::{self, ListItem},
        rule,
        tab_strip::TabStrip,
        text_field,
        thumbnail::Thumbnail,
        tree::addon_icon,
    },
};

pub(super) fn source_icon(source: SourceKind) -> Icon {
    addon_icon(source.addon_kind(), "", false)
}

fn placeholder(source: SourceKind) -> &'static str {
    match source {
        SourceKind::Modrinth | SourceKind::CurseForge | SourceKind::Hangar | SourceKind::Spigot => {
            "a name, or paste a link"
        }
        SourceKind::GitHub => "owner/repository, words, or a link",
        SourceKind::Maven => "group:artifact, then a repository if not Maven Central",
        SourceKind::Url => "paste a link to a file",
        SourceKind::File | SourceKind::Folder => "a path from the pack's folder",
        SourceKind::PaperMc => "server jar",
        SourceKind::Fabric | SourceKind::NeoForge | SourceKind::Forge => "server or client",
    }
}

fn lists_popular_ones(source: SourceKind) -> bool {
    matches!(
        source,
        SourceKind::Modrinth | SourceKind::CurseForge | SourceKind::Hangar | SourceKind::Spigot
    )
}

fn source_label(icons: IconSet, source: SourceKind, is_short: bool) -> String {
    match (icons, is_short) {
        (IconSet::Plain, _) => source.name().to_owned(),
        (_, true) => icons.icon(source_icon(source)).trim_end().to_owned(),
        (_, false) => icons.before(source_icon(source), source.name()),
    }
}

fn source_strip(app: &App, add: &AddPage, width: u16, has_keys: bool) -> TabStrip {
    let labels = |is_short_elsewhere: bool| -> TabStrip {
        let tabs = add.sources.iter().enumerate().map(|(index, source)| {
            let is_short = is_short_elsewhere && index != add.source;

            (
                source_label(app.icons(), *source, is_short),
                ClickTarget::Source(index),
            )
        });

        TabStrip {
            tabs: tabs.collect(),
            chosen: add.source,
            is_focused: has_keys && add.focused() == AddFocus::Types,
        }
    };
    let full = labels(false);

    match full.rows(width) {
        1 => full,
        _ => labels(true),
    }
}

fn draw_input(frame: &mut Frame, area: Rect, app: &mut App, add: &AddPage, has_keys: bool) {
    let [prompt, typed, busy] = Layout::horizontal([
        Constraint::Length(3),
        Constraint::Fill(1),
        Constraint::Length(3),
    ])
    .areas(area);
    let is_focused = has_keys && add.focused() == AddFocus::Input;
    if is_focused {
        frame.buffer_mut().set_style(area, app.colors.selected);
    }
    app.hits.add(area, ClickTarget::Input);

    frame.render_widget(
        Span::styled(
            format!(" {} ", app.icons().icon(Icon::Prompt)),
            app.colors.accent,
        ),
        prompt,
    );
    let hint = Span::styled(placeholder(add.source()), app.colors.dim);
    let cursor = text_field(frame, typed, &add.input, hint, Style::new());
    if add.results.searching {
        frame.render_widget(
            Span::styled(app.icons().icon(Icon::Busy), app.colors.dim),
            busy,
        );
    }
    if is_focused {
        frame.set_cursor_position(cursor);
    }
}

pub(super) fn downloads(app: &App, found: &SearchResult) -> Option<String> {
    let downloads = found.downloads?;

    Some(app.icons().before(Icon::Downloads, &count_of(downloads)))
}

fn thumbnail(found: &SearchResult) -> Thumbnail {
    match &found.icon {
        Some(url) => Thumbnail::Picture(PictureKey::thumbnail(url.clone())),
        None => Thumbnail::Empty,
    }
}

fn item(app: &App, index: usize, found: &SearchResult, has_thumbnail: bool) -> ListItem {
    let icons = app.icons();
    let mut spans = vec![Span::raw(found.title.clone())];
    let extras = [
        Some(found.note.clone()).filter(|note| !note.is_empty()),
        downloads(app, found),
    ];
    for extra in extras.into_iter().flatten() {
        spans.push(Span::styled(format!("  {extra}"), app.colors.dim));
    }
    let item = ListItem::choice(index, Line::from(spans));
    let item = if has_thumbnail {
        item.with_thumbnail(thumbnail(found))
    } else {
        item
    };
    let item = match &found.next_step {
        NextStep::Download(_) => {
            item.with_value(Span::styled(icons.icon(Icon::Downloads), app.colors.accent))
        }
        NextStep::Add(candidate) if !app.is_browsing() && found.can_be_added => {
            let was_just_added = app.added.contains(candidate);
            let (icon, style) = match (was_just_added, app.is_in_the_pack(candidate)) {
                (true, _) => (Icon::Done, app.colors.good),
                (false, true) => (Icon::Done, app.colors.dim),
                (false, false) => (Icon::Add, app.colors.accent),
            };
            let button = Span::styled(format!(" {}", icons.icon(icon)), style);

            item.with_button(button, ClickTarget::QuickAdd(index))
        }
        _ => item.with_value(Span::styled(icons.icon(Icon::Next), app.colors.dim)),
    };

    if found.description.is_empty() {
        item
    } else {
        let description = found.description.replace(['\r', '\n'], " ");

        item.with_below(Span::styled(description, app.colors.dim), 1)
    }
}

fn message(app: &App, results: &Results, has_typed: bool) -> Option<Line<'static>> {
    if let Some(problem) = &results.problem {
        let problem = app.icons().before(Icon::Error, problem);

        return Some(Line::styled(problem, app.colors.bad));
    }
    let is_nothing = results.found.is_empty() && !results.searching && has_typed;

    is_nothing.then(|| Line::styled("nothing found", app.colors.dim))
}

fn found_items(
    app: &App,
    results: &Results,
    has_typed: bool,
) -> Result<Vec<ListItem>, Line<'static>> {
    if let Some(message) = message(app, results, has_typed) {
        return Err(message);
    }
    let has_thumbnails = app.icon_painter().is_some()
        && app.pictures.are_shown()
        && results.found.iter().any(|found| found.icon.is_some());

    Ok(results
        .found
        .iter()
        .enumerate()
        .map(|(index, found)| item(app, index, found, has_thumbnails))
        .collect())
}

fn draw_found(
    frame: &mut Frame,
    area: Rect,
    app: &mut App,
    found: Result<Vec<ListItem>, Line<'static>>,
    at: list::At,
) {
    match found {
        Ok(items) => list::draw(frame, area, app, items, at),
        Err(message) => {
            let message = Paragraph::new(message).wrap(Wrap { trim: false });
            let inset = Rect {
                x: area.x + 1,
                width: area.width.saturating_sub(2),
                ..area
            };
            frame.render_widget(message, inset);
        }
    }
}

pub fn add(frame: &mut Frame, body: Rect, app: &mut App) {
    let searched = app
        .pages
        .iter()
        .rposition(|page| matches!(page, Page::Add(_)));
    let Some(at) = searched else {
        return;
    };
    let has_keys = at + 1 == app.pages.len();
    let Page::Add(add) = app.pages.remove(at) else {
        return;
    };
    let has_typed = !add.input.value().is_empty();
    let is_popular =
        !has_typed && lists_popular_ones(add.source()) && !add.results.found.is_empty();
    let strip = app
        .is_browsing()
        .then(|| source_strip(app, &add, body.width, has_keys));
    let strip_rows = strip.as_ref().map_or(0, |strip| strip.rows(body.width));
    let [sources, input, under, heading, found] = Layout::vertical([
        Constraint::Length(strip_rows),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(u16::from(is_popular)),
        Constraint::Fill(1),
    ])
    .areas(body);

    if let Some(strip) = strip {
        strip.draw(frame, sources, app);
    }
    draw_input(frame, input, app, &add, has_keys);
    rule(frame, under, app);
    frame.render_widget(Line::styled(" popular", app.colors.dim), heading);
    let list_at = if add.focused() == AddFocus::Results {
        list::At::Selected(add.results.selected)
    } else {
        list::At::ScrolledTo(add.results.selected)
    };
    let items = found_items(app, &add.results, has_typed);
    draw_found(frame, found, app, items, list_at);
    app.pages.insert(at, Page::Add(add));
}

pub fn choose(frame: &mut Frame, body: Rect, app: &mut App) {
    let Some(Page::Choose(choose)) = app.pages.pop() else {
        return;
    };
    if choose.results.searching {
        frame.render_widget(
            Span::styled(format!(" {}", app.icons().icon(Icon::Busy)), app.colors.dim),
            body,
        );
    }
    let items = found_items(app, &choose.results, true);
    let at = list::At::Selected(choose.results.selected);
    draw_found(frame, body, app, items, at);
    app.pages.push(Page::Choose(choose));
}
