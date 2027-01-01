use mcman_editing::{
    find::{NextStep, SearchResult},
    source_kind::SourceKind,
};
use mcman_model::addons::AddonSource;
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::Style,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};

use crate::{
    app::{ui::Ui, AddFocus, AddPage, App, Page, Results},
    hits::ClickTarget,
    icons::{Icon, IconSet},
    pictures::PictureKey,
    view::{
        list::{label_row::LabelRow, result_row::ResultRow, ItemList, ListPosition, ValueWords},
        project::count_of,
        rule,
        tab_strip::TabStrip,
        text_field,
        thumbnail::Thumbnail,
        tree::addon_icon,
    },
};

pub(crate) fn source_icon(source: SourceKind) -> Icon {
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
                source_label(app.ui.icons(), *source, is_short),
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
        frame.buffer_mut().set_style(area, app.ui.colors.selected);
    }
    app.ui.drawn.hits.add(area, ClickTarget::Input);

    frame.render_widget(
        Span::styled(
            format!(" {} ", app.ui.icons().icon(Icon::Prompt)),
            app.ui.colors.accent,
        ),
        prompt,
    );
    let hint = Span::styled(placeholder(add.source()), app.ui.colors.dim);
    let cursor = text_field(frame, typed, &add.input, hint, Style::new());
    if add.results.searching {
        frame.render_widget(
            Span::styled(app.ui.icons().icon(Icon::Busy), app.ui.colors.dim),
            busy,
        );
    }
    if is_focused {
        frame.set_cursor_position(cursor);
    }
}

pub(crate) fn downloads(ui: &Ui, found: &SearchResult) -> Option<String> {
    let downloads = found.downloads?;

    Some(ui.icons().before(Icon::Downloads, &count_of(downloads)))
}

fn thumbnail(found: &SearchResult) -> Thumbnail {
    match &found.icon {
        Some(url) => Thumbnail::Picture(PictureKey::thumbnail(url.clone())),
        None => Thumbnail::Empty,
    }
}

fn title_of(app: &App, found: &SearchResult) -> Line<'static> {
    let mut spans = vec![Span::raw(found.title.clone())];
    let extras = [
        Some(found.note.clone()).filter(|note| !note.is_empty()),
        downloads(&app.ui, found),
    ];
    for extra in extras.into_iter().flatten() {
        spans.push(Span::styled(format!("  {extra}"), app.ui.colors.dim));
    }

    Line::from(spans)
}

fn value_of(app: &App, index: usize, found: &SearchResult, added: &[AddonSource]) -> ValueWords {
    let icons = app.ui.icons();
    let words_only = |icon, style| ValueWords {
        words: Span::styled(icons.icon(icon), style).into(),
        on_click: None,
    };
    match &found.next_step {
        NextStep::Download(_) => words_only(Icon::Downloads, app.ui.colors.accent),
        NextStep::Add(addon) if !app.pack.is_browsing() && found.can_be_added => {
            let is_in_the_pack = app.pack.looked_up.is_in_the_pack(&app.pack.entries, addon);
            let (icon, style) = match (added.contains(addon), is_in_the_pack) {
                (true, _) => (Icon::Done, app.ui.colors.good),
                (false, true) => (Icon::Done, app.ui.colors.dim),
                (false, false) => (Icon::Add, app.ui.colors.accent),
            };

            ValueWords {
                words: Span::styled(format!(" {}", icons.icon(icon)), style).into(),
                on_click: Some(ClickTarget::QuickAdd(index)),
            }
        }
        _ => words_only(Icon::Next, app.ui.colors.dim),
    }
}

fn description_of(app: &App, found: &SearchResult) -> Option<Line<'static>> {
    let description = found.description.replace(['\r', '\n'], " ");

    (!description.is_empty()).then(|| Line::styled(description, app.ui.colors.dim))
}

fn result_row(app: &App, index: usize, found: &SearchResult, added: &[AddonSource]) -> ResultRow {
    ResultRow {
        index,
        title: title_of(app, found),
        thumbnail: thumbnail(found),
        value: value_of(app, index, found, added),
        description: description_of(app, found),
    }
}

fn label_row(app: &App, index: usize, found: &SearchResult, added: &[AddonSource]) -> LabelRow {
    let row =
        LabelRow::new(index, title_of(app, found)).with_value(value_of(app, index, found, added));

    match description_of(app, found) {
        Some(description) => row.with_below(description, 1),
        None => row,
    }
}

fn message(app: &App, results: &Results, has_typed: bool) -> Option<Line<'static>> {
    if let Some(problem) = &results.problem {
        let problem = app.ui.icons().before(Icon::Error, problem);

        return Some(Line::styled(problem, app.ui.colors.bad));
    }
    let is_nothing = results.found.is_empty() && !results.searching && has_typed;

    is_nothing.then(|| Line::styled("nothing found", app.ui.colors.dim))
}

fn found_list(
    app: &App,
    results: &Results,
    added: &[AddonSource],
    has_typed: bool,
) -> Result<ItemList, Line<'static>> {
    if let Some(message) = message(app, results, has_typed) {
        return Err(message);
    }
    let has_thumbnails = app.ui.icon_painter().is_some()
        && app.ui.pictures.are_shown()
        && results.found.iter().any(|found| found.icon.is_some());
    let found = results.found.iter().enumerate();

    Ok(if has_thumbnails {
        found
            .map(|(index, found)| result_row(app, index, found, added))
            .collect()
    } else {
        found
            .map(|(index, found)| label_row(app, index, found, added))
            .collect()
    })
}

fn draw_found(
    frame: &mut Frame,
    area: Rect,
    app: &mut App,
    found: Result<ItemList, Line<'static>>,
    position: ListPosition,
) {
    match found {
        Ok(list) => frame.render_stateful_widget(list.at(position), area, &mut app.ui),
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
        .pack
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
    rule(frame, under, &app.ui);
    frame.render_widget(Line::styled(" popular", app.ui.colors.dim), heading);
    let list_at = if add.focused() == AddFocus::Results {
        ListPosition::Selected(add.results.selected)
    } else {
        ListPosition::ScrolledTo(add.results.selected)
    };
    let list = found_list(app, &add.results, &add.added, has_typed);
    draw_found(frame, found, app, list, list_at);
    app.pages.insert(at, Page::Add(add));
}

pub fn choose(frame: &mut Frame, body: Rect, app: &mut App) {
    let Some(Page::Choose(choose)) = app.pages.pop() else {
        return;
    };
    if choose.results.searching {
        frame.render_widget(
            Span::styled(
                format!(" {}", app.ui.icons().icon(Icon::Busy)),
                app.ui.colors.dim,
            ),
            body,
        );
    }
    let added = app.add_page().map_or(&[][..], |add| &add.added);
    let list = found_list(app, &choose.results, added, true);
    let at = ListPosition::Selected(choose.results.selected);
    draw_found(frame, body, app, list, at);
    app.pages.push(Page::Choose(choose));
}
