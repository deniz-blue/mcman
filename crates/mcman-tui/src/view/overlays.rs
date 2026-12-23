use mcman_edit::Entry;
use mcman_ops::editing::FilePreview;
use mcman_types::Side;
use ratatui::{
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};

use crate::{
    app::{replies::not_locked, App, Details, Mode},
    diff::{self, LineKind},
    hits::Target,
    icons::{Icon, IconSet},
    view::{
        bold,
        tree::{pin_worth_marking, side_label},
        window::window,
    },
};

fn field(app: &App, label: &str, value: &str) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!(" {label:<10}"), app.colors.dim),
        Span::raw(value.to_owned()),
    ])
}

fn side_name(app: &App, side: Side) -> String {
    let icons = app.icons();

    match icons {
        IconSet::Plain => side.name().to_owned(),
        _ => format!("{} {}", side_label(icons, side), side.name()),
    }
}

fn detail_lines(app: &App, entry: &Entry, details: &Details) -> Vec<Line<'static>> {
    let mut lines = vec![Line::styled(format!(" {}", app.title(entry)), bold())];
    let info = app.info(entry);

    if let Some(info) = info {
        let page = format!("https://modrinth.com/project/{}", info.slug);
        lines.push(field(app, "page", &page));
    }
    let side = entry.side.own.or(entry.side.inherited);
    lines.push(field(
        app,
        "side",
        &side_name(app, side.unwrap_or(Side::Both)),
    ));
    for (label, value) in &entry.details {
        lines.push(field(app, label, value));
    }
    let needed = app.needed_by(entry);
    if !needed.is_empty() {
        lines.push(field(app, "needed by", &needed.join(", ")));
    }
    if entry.modrinth.is_some() {
        lines.push(Line::default());
        lines.extend(release_lines(
            app,
            entry,
            info.and_then(|i| i.version_number.as_deref()),
            details,
        ));
    }

    lines
}

fn release_lines(
    app: &App,
    entry: &Entry,
    held: Option<&str>,
    details: &Details,
) -> Vec<Line<'static>> {
    let Some(releases) = &details.releases else {
        return vec![Line::styled(
            format!(" {}", app.icons().icon(Icon::Busy)),
            app.colors.dim,
        )];
    };
    let current = entry.version.as_deref().or(held);

    releases
        .iter()
        .map(|release| {
            let number = &release.release.version_number;
            let is_current = current == Some(number.as_str())
                || current == Some(release.release.version_id.as_str());
            let marker = match (is_current, app.icons()) {
                (true, IconSet::Plain) => "*",
                (true, _) => "●",
                (false, _) => " ",
            };

            Line::from(vec![
                Span::styled(format!(" {marker} "), app.colors.accent),
                Span::raw(format!("{number}  ")),
                Span::styled(
                    format!("{}  {}", release.date, release.channel),
                    app.colors.dim,
                ),
            ])
        })
        .collect()
}

fn last_scroll(text: &Paragraph, area: Rect) -> usize {
    text.line_count(area.width)
        .saturating_sub(usize::from(area.height))
}

fn scrolled(frame: &mut Frame, area: Rect, lines: Vec<Line<'static>>, scroll: u16) -> u16 {
    let text = Paragraph::new(lines).wrap(Wrap { trim: false });
    let last = u16::try_from(last_scroll(&text, area)).unwrap_or(u16::MAX);
    let scroll = scroll.min(last);
    frame.render_widget(text.scroll((scroll, 0)), area);

    scroll
}

pub fn details(frame: &mut Frame, area: Rect, app: &mut App) {
    let Mode::Details(details) = &app.mode else {
        return;
    };
    let Some(entry) = Entry::find(&app.entries, &details.id) else {
        return;
    };
    let lines = detail_lines(app, &entry, details);
    let wanted = details.scroll;
    let scroll = scrolled(frame, area, lines, wanted);

    if let Mode::Details(details) = &mut app.mode {
        details.scroll = scroll;
    }
}

fn preview_lines(app: &App) -> Vec<Line<'static>> {
    let Mode::Preview(preview) = &app.mode else {
        return Vec::new();
    };
    let shown = preview
        .path
        .strip_prefix(app.root())
        .unwrap_or(&preview.path);
    let mut lines = vec![
        Line::styled(format!(" {}", shown.display()), bold()),
        Line::default(),
    ];

    match &preview.content {
        None => lines.push(Line::styled(
            format!(" {}", app.icons().icon(Icon::Busy)),
            app.colors.dim,
        )),
        Some(Err(error)) => lines.push(Line::styled(
            format!(" {}", app.icons().before(Icon::Error, error)),
            app.colors.bad,
        )),
        Some(Ok(FilePreview::Jar(fields))) => {
            lines.extend(fields.iter().map(|(label, value)| field(app, label, value)));
        }
        Some(Ok(FilePreview::Binary { size })) => {
            lines.push(Line::styled(
                format!(" not text, {size} bytes"),
                app.colors.dim,
            ));
        }
        Some(Ok(FilePreview::Text { text, is_cut })) => {
            lines.extend(
                text.lines()
                    .map(|line| Line::raw(format!(" {}", line.replace('\t', "    ")))),
            );
            if *is_cut {
                lines.push(Line::styled(" only the first 64 kB", app.colors.dim));
            }
        }
    }

    lines
}

pub fn preview(frame: &mut Frame, area: Rect, app: &mut App) {
    let lines = preview_lines(app);
    let Mode::Preview(preview) = &mut app.mode else {
        return;
    };
    preview.scroll = scrolled(frame, area, lines, preview.scroll);
}

pub fn diff(frame: &mut Frame, area: Rect, app: &mut App) {
    let root = app.root().to_owned();
    let colors = app.colors;
    let Mode::Diff { plan, scroll } = &mut app.mode else {
        return;
    };
    let mut lines: Vec<(LineKind, String)> = plan
        .lock_problem
        .iter()
        .map(|problem| (LineKind::Removed, not_locked(problem)))
        .collect();
    lines.extend(diff::lines(&plan.changes, &root));
    let text: Vec<Line> = lines
        .into_iter()
        .map(|(kind, line)| {
            let style = match kind {
                LineKind::File => bold(),
                LineKind::Hunk => colors.dim,
                LineKind::Added => colors.good,
                LineKind::Removed => colors.bad,
                LineKind::Same => Style::new(),
            };

            Line::styled(line, style)
        })
        .collect();

    let text = Paragraph::new(text).wrap(Wrap { trim: false });
    *scroll = (*scroll).min(last_scroll(&text, area));
    let from = u16::try_from(*scroll).unwrap_or(u16::MAX);

    frame.render_widget(text.scroll((from, 0)), area);
}

pub fn side(frame: &mut Frame, area: Rect, app: &mut App, chosen: usize) {
    let choices = app.document.side_choices();
    let inside = window(frame, app, area, (22, choices.len() as u16 + 2), "side");

    for (index, side) in choices.iter().enumerate() {
        let line = Rect {
            y: inside.y + index as u16,
            height: 1,
            ..inside
        }
        .intersection(inside);
        let name = side.map_or("inherit".to_owned(), |side| side_name(app, side));
        app.hits.add(line, Target::Side(index));
        frame.render_widget(Span::raw(format!(" {name}")), line);
        if index == chosen {
            frame.buffer_mut().set_style(line, app.colors.selected);
        }
    }
}

const KEYS: [(&str, &str); 19] = [
    ("j k", "move the cursor"),
    ("h l", "fold, open"),
    ("enter", "details, preview, fold"),
    ("space", "mark"),
    ("a", "add"),
    ("tab", "next source while adding"),
    ("u", "update"),
    ("d", "remove"),
    ("m", "pick up, put down"),
    ("s", "side"),
    ("e", "edit a file in $EDITOR"),
    ("/", "filter"),
    ("esc", "cancel, back"),
    ("ctrl+z", "undo"),
    ("w", "save"),
    (",", "settings"),
    ("q", "quit"),
    ("click", "select, double to open"),
    ("wheel", "scroll"),
];

const LEGEND: [(Icon, &str); 21] = [
    (Icon::FolderClosed, "folder in the pack"),
    (Icon::CopiedFolder, "copies a folder from disk"),
    (Icon::Guide, "on disk, copied as it is"),
    (Icon::Group, "group"),
    (Icon::Package, "package"),
    (Icon::Mod, "mod"),
    (Icon::Plugin, "plugin"),
    (Icon::ResourcePack, "resource pack"),
    (Icon::Shader, "shader"),
    (Icon::Config, "config file"),
    (Icon::Jar, "jar"),
    (Icon::Client, "client"),
    (Icon::Server, "server"),
    (Icon::Overwrite, "overwrites on update"),
    (Icon::Keep, "keeps the player's file"),
    (Icon::Newer, "newer version"),
    (Icon::Pinned, "pinned"),
    (Icon::Unpinned, "not pinned"),
    (Icon::Unsaved, "unsaved"),
    (Icon::GitHub, "from GitHub"),
    (Icon::Url, "from a link"),
];

fn help_lines(app: &App, two_columns: bool) -> Vec<Line<'static>> {
    let icons = app.icons();
    let keys = KEYS
        .into_iter()
        .filter(|(key, _)| *key != "s" || !app.document.side_choices().is_empty());
    let keys: Vec<Line> = keys.map(|(key, what)| field(app, key, what)).collect();
    let marked = pin_worth_marking(app.header.new_entries_are_pinned);
    let legend: Vec<(&str, &str)> = LEGEND
        .into_iter()
        .filter(|(icon, _)| !matches!(icon, Icon::Pinned | Icon::Unpinned) || *icon == marked)
        .map(|(icon, what)| (icons.icon(icon), what))
        .filter(|(icon, what)| !icon.is_empty() && icon != what)
        .collect();
    let legend = legend
        .into_iter()
        .map(|(icon, what)| {
            let gap = " ".repeat(6usize.saturating_sub(Span::raw(icon).width()));

            vec![Span::raw(format!(" {icon}{gap}")), Span::raw(what)]
        })
        .collect::<Vec<_>>();

    if !two_columns {
        let mut lines = keys;
        lines.push(Line::default());
        lines.extend(legend.into_iter().map(Line::from));
        return lines;
    }
    let rows = keys.len().max(legend.len());
    let mut keys = keys.into_iter();
    let mut legend = legend.into_iter();

    (0..rows)
        .map(|_| {
            let mut spans = keys.next().map(|line| line.spans).unwrap_or_default();
            let used: usize = spans.iter().map(Span::width).sum();
            spans.push(Span::raw(" ".repeat(40usize.saturating_sub(used))));
            spans.extend(legend.next().unwrap_or_default());

            Line::from(spans)
        })
        .collect()
}

pub fn help(frame: &mut Frame, area: Rect, app: &mut App) {
    let title = app.icons().before(Icon::Details, "keys");
    let size = (area.width.min(80), area.height);
    let inside = window(frame, app, area, size, &title);
    let lines = help_lines(app, inside.width >= 72);
    let Mode::Help { scroll } = app.mode else {
        return;
    };
    let scroll = scrolled(frame, inside, lines, scroll);
    app.mode = Mode::Help { scroll };
}
