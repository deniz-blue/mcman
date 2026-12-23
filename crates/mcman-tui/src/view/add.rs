use mcman_ops::editing::{Candidate, Found, ProjectKind, SourceKind, Then};
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::Style,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};

use crate::{
    app::{AddWindow, App, Mode},
    hits::Target,
    icons::{Icon, IconSet},
    view::{bold, window::window},
};

const WIDEST: u16 = 110;
const MARGIN_FROM: u16 = 84;

fn source_icon(source: SourceKind) -> Icon {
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

fn kind_icon(kind: ProjectKind) -> Icon {
    match kind {
        ProjectKind::Mod => Icon::Mod,
        ProjectKind::Plugin => Icon::Plugin,
        ProjectKind::ResourcePack => Icon::ResourcePack,
        ProjectKind::Shader => Icon::Shader,
        ProjectKind::DataPack => Icon::DataPack,
    }
}

fn icon_of(window: &AddWindow, found: &Found) -> Option<Icon> {
    Some(match &found.then {
        Then::Type(_) => Icon::FolderClosed,
        Then::Add(Candidate::File { .. }) => Icon::PlainFile,
        Then::Add(Candidate::Folder { .. }) => Icon::Add,
        Then::Add(Candidate::Url { .. }) => Icon::Url,
        Then::Add(Candidate::Hangar { .. }) => Icon::Plugin,
        Then::Add(Candidate::PaperMc { .. } | Candidate::FabricLoader) => Icon::Jar,
        Then::Add(Candidate::Modrinth { .. } | Candidate::CurseForge { .. }) => {
            kind_icon(window.kind)
        }
        Then::Open(_) if window.behind.is_empty() => Icon::GitHub,
        _ => return None,
    })
}

fn tabs(frame: &mut Frame, area: Rect, app: &mut App, window: &AddWindow, dry_run: bool) -> u16 {
    let icons = app.icons();
    let (mut x, mut y) = (0, 0);

    for (index, source) in window.sources.iter().enumerate() {
        let name = match icons {
            IconSet::Plain => source.name().to_owned(),
            _ => icons.before(source_icon(*source), source.name()),
        };
        let marked = match (icons, index == window.source) {
            (IconSet::Plain, true) => format!("[{name}]"),
            _ => format!(" {name} "),
        };
        let width = Span::raw(marked.as_str()).width() as u16;
        if x + width > area.width && x > 0 {
            (x, y) = (0, y + 1);
        }
        if !dry_run && y < area.height {
            let tab = Rect::new(area.x + x, area.y + y, width.min(area.width - x), 1);
            let hovered = app.pointer.is_some_and(|pointer| tab.contains(pointer));
            let style = match (index == window.source, hovered) {
                (true, _) => app.colors.selected.patch(bold()),
                (_, true) => app.colors.hover,
                _ => Style::new(),
            };
            app.hits.add(tab, Target::Source(index));
            frame.render_widget(Span::styled(marked, style), tab);
        }
        x += width;
    }

    y + 1
}

fn title(app: &App, window: &AddWindow) -> String {
    let icons = app.icons();
    let source = window.source();
    let folder = match source {
        SourceKind::Hangar => ProjectKind::Plugin.folder(),
        _ => window.kind.folder(),
    };
    let (_, place) = app.place_for(folder, source);
    let place = format!("{}/", place.trim_end_matches('/'));

    icons.before(
        Icon::Add,
        &format!("into {}", icons.before(Icon::FolderOpen, &place)),
    )
}

pub fn draw(frame: &mut Frame, body: Rect, app: &mut App) {
    let mode = std::mem::replace(&mut app.mode, Mode::Tree);
    if let Mode::Add(add) = &mode {
        draw_window(frame, body, app, add);
    }
    app.mode = mode;
}

fn draw_window(frame: &mut Frame, body: Rect, app: &mut App, add: &AddWindow) {
    let margin = if body.width >= MARGIN_FROM { 2 } else { 0 };
    let size = ((body.width - margin * 2).min(WIDEST), body.height);
    let title = title(app, add);
    let inside = window(frame, app, body, size, &title);
    let tab_rows = tabs(frame, inside, app, add, true);
    let [sources, input, rule, heading, list] = Layout::vertical([
        Constraint::Length(tab_rows),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(u16::from(add.heading.is_some())),
        Constraint::Fill(1),
    ])
    .areas(inside);

    tabs(frame, sources, app, add, false);
    draw_input(frame, input, app, add);
    let line = match app.icons() {
        IconSet::Plain => "-",
        _ => "─",
    };
    frame.render_widget(
        Line::styled(line.repeat(usize::from(rule.width)), app.colors.dim),
        rule,
    );
    if let Some(of) = &add.heading {
        let back = app.icons().before(Icon::Back, of);
        app.hits.add(
            heading,
            Target::Key(ratatui::crossterm::event::KeyCode::Esc.into()),
        );
        frame.render_widget(Line::styled(format!(" {back}"), bold()), heading);
    }
    draw_list(frame, list, app, add);
}

fn draw_input(frame: &mut Frame, area: Rect, app: &App, add: &AddWindow) {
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
    frame.render_widget(
        Paragraph::new(add.input.value()).scroll((0, scroll as u16)),
        typed,
    );
    if add.searching {
        frame.render_widget(
            Span::styled(app.icons().icon(Icon::Busy), app.colors.dim),
            busy,
        );
    }
    let cursor = add.input.visual_cursor().saturating_sub(scroll) as u16;
    frame.set_cursor_position((typed.x + cursor, typed.y));
}

fn message(app: &App, add: &AddWindow) -> Option<Line<'static>> {
    if let Some(problem) = &add.problem {
        let problem = app.icons().before(Icon::Error, problem);

        return Some(Line::styled(problem, app.colors.bad));
    }
    if !add.found.is_empty() || add.searching {
        return None;
    }
    let text = match add.input.value().is_empty() {
        true => placeholder(add.source()),
        false => "nothing found",
    };

    Some(Line::styled(text, app.colors.dim))
}

fn count_of(downloads: u64) -> String {
    match downloads {
        0..1_000 => downloads.to_string(),
        1_000..1_000_000 => format!("{}k", downloads / 1_000),
        _ => format!("{:.1}M", downloads as f64 / 1_000_000.0),
    }
}

fn item(app: &App, add: &AddWindow, found: &Found) -> (Line<'static>, Paragraph<'static>) {
    let icons = app.icons();
    let title = match icon_of(add, found) {
        Some(icon) if icons.has_pictures() => icons.before(icon, &found.title),
        _ => found.title.clone(),
    };
    let mut spans = vec![Span::raw(format!(" {title}"))];
    if !found.note.is_empty() {
        spans.push(Span::styled(format!("  {}", found.note), app.colors.dim));
    }
    if let Some(downloads) = found.downloads {
        let downloads = icons.before(Icon::Downloads, &count_of(downloads));
        spans.push(Span::styled(format!("  {downloads}"), app.colors.dim));
    }
    let description = found.description.replace(['\r', '\n'], " ");
    let description =
        Paragraph::new(Line::styled(description, app.colors.dim)).wrap(Wrap { trim: true });

    (Line::from(spans), description)
}

fn draw_list(frame: &mut Frame, area: Rect, app: &mut App, add: &AddWindow) {
    if let Some(message) = message(app, add) {
        let message = Paragraph::new(message).wrap(Wrap { trim: false });
        let inset = Rect {
            x: area.x + 1,
            width: area.width.saturating_sub(2),
            ..area
        };
        frame.render_widget(message, inset);
        return;
    }
    let text_width = area.width.saturating_sub(5);
    let items: Vec<_> = add
        .found
        .iter()
        .map(|found| {
            let (title, description) = item(app, add, found);
            let below = match found.description.is_empty() {
                true => 0,
                false => description.line_count(text_width).min(2) as u16,
            };

            (title, description, below)
        })
        .collect();

    let mut first = 0;
    let through_selected = |first: usize| -> u16 {
        items
            .iter()
            .take(add.selected + 1)
            .skip(first)
            .map(|(_, _, below)| below + 1)
            .sum()
    };
    while first < add.selected && through_selected(first) > area.height {
        first += 1;
    }

    let mut y = area.y;
    for (index, (title, description, below)) in items.into_iter().enumerate().skip(first) {
        let row = Rect {
            y,
            height: below + 1,
            ..area
        }
        .intersection(area);
        if row.height == 0 {
            break;
        }
        let hovered = app.pointer.is_some_and(|pointer| row.contains(pointer));
        let style = match (index == add.selected, hovered) {
            (true, _) => Some(app.colors.selected),
            (_, true) => Some(app.colors.hover),
            _ => None,
        };
        if let Some(style) = style {
            frame.buffer_mut().set_style(row, style);
        }
        app.hits.add(row, Target::Found(index));
        frame.render_widget(title, Rect { height: 1, ..row });
        let under = Rect {
            x: row.x + 4,
            y: row.y + 1,
            width: text_width,
            height: row.height - 1,
        };
        frame.render_widget(description, under);
        y += row.height;
    }
}
