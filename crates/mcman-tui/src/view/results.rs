use mcman_ops::editing::{Candidate, Found, ProjectKind, SourceKind, Then};
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::Style,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::view::project::count_of;
use crate::{
    app::{AddPage, App, Page, Results},
    hits::Target,
    icons::{Icon, IconSet},
    pictures::PictureKey,
    view::{
        bold,
        list::{self, Item},
        rule,
        tree::file_icon,
    },
};

pub(super) fn source_icon(source: SourceKind) -> Icon {
    match source {
        SourceKind::Modrinth => Icon::Modrinth,
        SourceKind::CurseForge => Icon::CurseForge,
        SourceKind::Hangar => Icon::Hangar,
        SourceKind::GitHub => Icon::GitHub,
        SourceKind::Maven => Icon::Maven,
        SourceKind::Url => Icon::Url,
        SourceKind::File => Icon::PlainFile,
        SourceKind::Folder => Icon::FolderClosed,
        SourceKind::PaperMc => Icon::PaperMc,
        SourceKind::Fabric => Icon::Fabric,
    }
}

fn placeholder(source: SourceKind) -> &'static str {
    match source {
        SourceKind::Modrinth | SourceKind::CurseForge | SourceKind::Hangar => {
            "a name, or paste a link"
        }
        SourceKind::GitHub => "owner/repository, words, or a link",
        SourceKind::Maven => "group:artifact, then a repository if not Maven Central",
        SourceKind::Url => "paste a link to a file",
        SourceKind::File | SourceKind::Folder => "a path from the pack's folder",
        SourceKind::PaperMc | SourceKind::Fabric => "server jar",
    }
}

fn lists_popular_ones(source: SourceKind) -> bool {
    matches!(
        source,
        SourceKind::Modrinth | SourceKind::CurseForge | SourceKind::Hangar
    )
}

pub(super) fn kind_icon(kind: ProjectKind) -> Icon {
    match kind {
        ProjectKind::Mod | ProjectKind::Plugin => Icon::Jar,
        ProjectKind::ResourcePack => Icon::ResourcePack,
        ProjectKind::Shader => Icon::Shader,
        ProjectKind::DataPack => Icon::DataPack,
    }
}

pub(super) fn icon_of(kind: ProjectKind, found: &Found) -> Icon {
    match &found.then {
        Then::Type(_) => Icon::FolderClosed,
        Then::Add(Candidate::File { path }) => file_icon(path),
        Then::Add(Candidate::Folder { .. }) => Icon::FolderClosed,
        Then::Add(Candidate::Url { url }) => file_icon(url),
        Then::Add(Candidate::Hangar { .. }) => Icon::Jar,
        Then::Add(Candidate::PaperMc { .. } | Candidate::FabricLoader) => Icon::ServerJar,
        Then::Add(Candidate::Modrinth { .. } | Candidate::CurseForge { .. }) => kind_icon(kind),
        Then::Add(Candidate::GitHub { .. } | Candidate::Maven { .. }) => Icon::Jar,
        Then::Open(_) => Icon::GitHub,
    }
}

fn source_label(icons: IconSet, source: SourceKind, is_short: bool) -> String {
    match (icons, is_short) {
        (IconSet::Plain, _) => source.name().to_owned(),
        (_, true) => icons.icon(source_icon(source)).trim_end().to_owned(),
        (_, false) => icons.before(source_icon(source), source.name()),
    }
}

fn source_labels(icons: IconSet, add: &AddPage, width: usize) -> Vec<String> {
    let labels = |is_short_elsewhere: bool| -> Vec<String> {
        add.sources
            .iter()
            .enumerate()
            .map(|(index, source)| {
                let is_current = index == add.source;
                let label = source_label(icons, *source, is_short_elsewhere && !is_current);

                match (icons, is_current) {
                    (IconSet::Plain, true) => format!("[{label}]"),
                    _ => format!(" {label} "),
                }
            })
            .collect()
    };
    let full = labels(false);
    match full.iter().map(|label| label.width()).sum::<usize>() <= width {
        true => full,
        false => labels(true),
    }
}

fn draw_sources(frame: &mut Frame, area: Rect, app: &mut App, labels: Vec<String>, current: usize) {
    let through_current = |first: usize| -> usize {
        labels[first..=current]
            .iter()
            .map(|label| label.width())
            .sum()
    };
    let mut first = 0;
    while first < current && through_current(first) > usize::from(area.width) {
        first += 1;
    }
    let mut x = area.x;

    for (index, label) in labels.into_iter().enumerate().skip(first) {
        let width = label.width() as u16;
        if x + width > area.right() {
            break;
        }
        let place = Rect::new(x, area.y, width, 1);
        let hovered = app.pointer.is_some_and(|pointer| place.contains(pointer));
        let style = match (index == current, hovered) {
            (true, _) => app.colors.selected.patch(bold()),
            (_, true) => app.colors.hover,
            _ => Style::new(),
        };
        app.hits.add(place, Target::Source(index));
        frame.render_widget(Span::styled(label, style), place);
        x += width;
    }
}

fn draw_input(frame: &mut Frame, area: Rect, app: &App, add: &AddPage) {
    let [prompt, typed, busy] = Layout::horizontal([
        Constraint::Length(3),
        Constraint::Fill(1),
        Constraint::Length(3),
    ])
    .areas(area);
    let scroll = add
        .input
        .visual_scroll(usize::from(typed.width).saturating_sub(1));

    frame.render_widget(
        Span::styled(
            format!(" {} ", app.icons().icon(Icon::Prompt)),
            app.colors.accent,
        ),
        prompt,
    );
    match add.input.value() {
        "" => frame.render_widget(
            Span::styled(placeholder(add.source()), app.colors.dim),
            typed,
        ),
        value => frame.render_widget(Paragraph::new(value).scroll((0, scroll as u16)), typed),
    }
    if add.results.searching {
        frame.render_widget(
            Span::styled(app.icons().icon(Icon::Busy), app.colors.dim),
            busy,
        );
    }
    let cursor = add.input.visual_cursor().saturating_sub(scroll) as u16;
    frame.set_cursor_position((typed.x + cursor, typed.y));
}

pub(super) fn downloads(app: &App, found: &Found) -> Option<String> {
    let downloads = found.downloads?;

    Some(app.icons().before(Icon::Downloads, &count_of(downloads)))
}

fn item(app: &App, kind: ProjectKind, index: usize, found: &Found) -> Item {
    let icons = app.icons();
    let title = match icons.has_pictures() {
        true => icons.before(icon_of(kind, found), &found.title),
        false => found.title.clone(),
    };
    let mut spans = vec![Span::raw(title)];
    let is_shown = app.icon_painter().is_some() && app.pictures.are_shown();
    let picture = found.icon.clone().filter(|_| is_shown).map(|url| {
        let column = spans[0].width() as u16 + 1;
        spans.push(Span::raw("   "));

        (column, PictureKey::beside_a_name(url))
    });
    let extras = [
        Some(found.note.clone()).filter(|note| !note.is_empty()),
        downloads(app, found),
    ];
    for extra in extras.into_iter().flatten() {
        spans.push(Span::styled(format!("  {extra}"), app.colors.dim));
    }
    let item = Item::choice(index, Line::from(spans));
    let item = match picture {
        Some((column, key)) => item.with_picture(column, key),
        None => item,
    };
    let item = match &found.then {
        Then::Add(candidate) => {
            let was_just_added = app.added.contains(candidate);
            let (icon, style) = match (was_just_added, app.is_in_the_pack(candidate)) {
                (true, _) => (Icon::Done, app.colors.good),
                (false, true) => (Icon::Done, app.colors.dim),
                (false, false) => (Icon::Add, app.colors.accent),
            };
            let button = Span::styled(format!(" {}", icons.icon(icon)), style);

            item.with_button(button, Target::QuickAdd(index))
        }
        _ => item.with_value(Span::styled(icons.icon(Icon::Next), app.colors.dim)),
    };

    match found.description.is_empty() {
        true => item,
        false => {
            let description = found.description.replace(['\r', '\n'], " ");

            item.with_below(Span::styled(description, app.colors.dim), 2)
        }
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

fn draw_found(
    frame: &mut Frame,
    area: Rect,
    app: &mut App,
    (kind, has_typed): (ProjectKind, bool),
    results: &Results,
) {
    if let Some(message) = message(app, results, has_typed) {
        let message = Paragraph::new(message).wrap(Wrap { trim: false });
        let inset = Rect {
            x: area.x + 1,
            width: area.width.saturating_sub(2),
            ..area
        };
        frame.render_widget(message, inset);
        return;
    }
    let items = results
        .found
        .iter()
        .enumerate()
        .map(|(index, found)| item(app, kind, index, found))
        .collect();

    list::draw(frame, area, app, items, results.selected);
}

pub fn add(frame: &mut Frame, body: Rect, app: &mut App) {
    let Some(Page::Add(add)) = app.pages.pop() else {
        return;
    };
    let has_typed = !add.input.value().is_empty();
    let is_popular =
        !has_typed && lists_popular_ones(add.source()) && !add.results.found.is_empty();
    let [input, sources, under, heading, found] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(u16::from(is_popular)),
        Constraint::Fill(1),
    ])
    .areas(body);

    draw_input(frame, input, app, &add);
    let labels = source_labels(app.icons(), &add, usize::from(sources.width));
    draw_sources(frame, sources, app, labels, add.source);
    rule(frame, under, app);
    frame.render_widget(Line::styled(" popular", app.colors.dim), heading);
    let kind = match add.source() {
        SourceKind::Hangar => ProjectKind::Plugin,
        _ => add.kind,
    };
    draw_found(frame, found, app, (kind, has_typed), &add.results);
    app.pages.push(Page::Add(add));
}

pub fn choose(frame: &mut Frame, body: Rect, app: &mut App) {
    let kind = app.add_page().map_or(ProjectKind::Mod, |add| add.kind);
    let Some(Page::Choose(choose)) = app.pages.pop() else {
        return;
    };
    if choose.results.searching {
        frame.render_widget(
            Span::styled(format!(" {}", app.icons().icon(Icon::Busy)), app.colors.dim),
            body,
        );
    }
    draw_found(frame, body, app, (kind, true), &choose.results);
    app.pages.push(Page::Choose(choose));
}
