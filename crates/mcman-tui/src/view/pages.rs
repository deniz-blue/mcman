use mcman_edit::{Entry, EntryKind};
use mcman_ops::editing::{FilePreview, PackFile};
use mcman_types::Side;
use ratatui::{
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};

use crate::{
    app::{replies::not_locked, App, Details, Page},
    diff::{self, LineKind},
    icons::{Icon, IconSet},
    view::{
        bold,
        list::{self, Item},
        tree::{pin_worth_marking, side_label},
    },
};

fn field(app: &App, label: &str, value: &str) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!(" {label:<10}"), app.colors.dim),
        Span::raw(value.to_owned()),
    ])
}

pub(super) fn side_name(app: &App, side: Side) -> String {
    let icons = app.icons();

    match icons {
        IconSet::Plain => side.name().to_owned(),
        _ => format!("{} {}", side_label(icons, side), side.name()),
    }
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

fn count_of(entries: &[Entry], wanted: &dyn Fn(&Entry) -> bool) -> usize {
    entries
        .iter()
        .map(|entry| usize::from(wanted(entry)) + count_of(&entry.children, wanted))
        .sum()
}

fn problem_line(app: &App, problem: &str) -> Line<'static> {
    let marked = app.icons().before(Icon::Error, problem);

    Line::styled(format!(" {marked}"), app.colors.bad)
}

fn pack_lines(app: &App) -> Vec<Line<'static>> {
    let header = &app.header;
    let icons = app.icons();
    let title = icons.before(Icon::Pack, &header.name);
    let mut lines = vec![Line::styled(format!(" {title}"), bold()), Line::default()];
    lines.extend(
        app.problems
            .iter()
            .map(|problem| problem_line(app, problem)),
    );

    if let Some(minecraft) = &header.minecraft {
        lines.push(field(app, "minecraft", minecraft));
    }
    if !header.loaders.is_empty() {
        lines.push(field(app, "loader", &header.loaders.join(", ")));
    }
    let mut label = "targets";
    for target in &header.targets {
        let name = icons.before(Icon::Target, &target.name);
        let kind = target.kind.type_name();
        lines.push(field(app, label, &format!("{name}  {kind}")));
        label = "";
    }
    let file = app.file_path().display().to_string();
    let format = match app.file {
        PackFile::Manifest(_) => "mcman",
        PackFile::Packwiz(_) => "packwiz",
    };
    lines.push(field(app, "format", format));
    lines.push(field(app, "file", &file));
    let entries = count_of(&app.entries, &|entry| {
        !entry.kind.holds_entries() && !entry.kind.is_on_disk()
    });
    lines.push(field(app, "entries", &entries.to_string()));
    let folders = count_of(&app.entries, &|entry| entry.kind == EntryKind::CopiedFolder);
    if folders > 0 {
        lines.push(field(app, "use folder", &folders.to_string()));
    }

    lines
}

pub fn pack(frame: &mut Frame, area: Rect, app: &mut App) {
    let lines = pack_lines(app);
    let Some(Page::Pack { scroll }) = app.page_mut() else {
        return;
    };
    *scroll = scrolled(frame, area, lines, *scroll);
}

fn detail_lines(app: &App, entry: &Entry, details: &Details) -> Vec<Line<'static>> {
    let mut lines = vec![Line::styled(format!(" {}", app.title(entry)), bold())];
    lines.extend(
        entry
            .problem
            .iter()
            .map(|problem| problem_line(app, problem)),
    );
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

pub fn details(frame: &mut Frame, area: Rect, app: &mut App) {
    let Page::Details(details) = app.page() else {
        return;
    };
    let Some(entry) = Entry::find(&app.entries, &details.id) else {
        return;
    };
    let lines = detail_lines(app, &entry, details);
    if let Some(Page::Details(details)) = app.page_mut() {
        details.scroll = scrolled(frame, area, lines, details.scroll);
    }
}

fn preview_lines(app: &App) -> Vec<Line<'static>> {
    let Page::Preview(preview) = app.page() else {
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
    if let Some(Page::Preview(preview)) = app.page_mut() {
        preview.scroll = scrolled(frame, area, lines, preview.scroll);
    }
}

pub fn diff(frame: &mut Frame, area: Rect, app: &mut App) {
    let root = app.root().to_owned();
    let colors = app.colors;
    let Some(Page::Diff { plan, scroll }) = app.page_mut() else {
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

pub fn side(frame: &mut Frame, area: Rect, app: &mut App) {
    let Page::Side(page) = app.page() else {
        return;
    };
    let selected = page.selected;
    let items = app
        .document
        .side_choices()
        .iter()
        .enumerate()
        .map(|(index, side)| {
            let name = side.map_or("inherit".to_owned(), |side| side_name(app, side));

            Item::choice(index, name)
        })
        .collect();

    list::draw(frame, area, app, items, selected);
}

const KEYS: [(&str, &str); 21] = [
    ("j k", "move the cursor"),
    ("h l", "fold, open"),
    ("enter", "open"),
    ("esc", "back, as backspace"),
    ("a", "add"),
    ("d", "remove"),
    ("u", "update"),
    ("m", "pick up, put down"),
    ("s", "side"),
    ("ctrl+z", "undo"),
    ("w", "save"),
    ("space", "mark"),
    ("/", "filter"),
    ("e", "edit a file in $EDITOR"),
    ("tab", "next source or section"),
    ("o", "open a project in the browser"),
    ("alt+enter", "add without opening"),
    ("ctrl+t", "where to add"),
    (",", "settings"),
    ("q", "quit"),
    ("mouse", "click, double to open"),
];

const LEGEND: [(Icon, &str); 21] = [
    (Icon::Pack, "the pack"),
    (Icon::FolderClosed, "dir"),
    (Icon::CopiedFolder, "use folder"),
    (Icon::Guide, "on disk, inside use folder"),
    (Icon::Group, "group"),
    (Icon::Package, "package"),
    (Icon::Jar, "mod, plugin, jar"),
    (Icon::ServerJar, "server jar"),
    (Icon::ResourcePack, "resource pack"),
    (Icon::Shader, "shader"),
    (Icon::Config, "config file"),
    (Icon::Client, "client"),
    (Icon::Server, "server"),
    (Icon::Overwrite, "overwrites on update"),
    (Icon::Keep, "keeps the player's file"),
    (Icon::Newer, "newer version"),
    (Icon::Pinned, "pinned"),
    (Icon::Unpinned, "not pinned"),
    (Icon::Unsaved, "unsaved"),
    (Icon::GitHub, "use github"),
    (Icon::Url, "use download"),
];

fn help_lines(app: &App, two_columns: bool) -> Vec<Line<'static>> {
    let icons = app.icons();
    let keys = KEYS
        .into_iter()
        .filter(|(key, _)| *key != "s" || !app.document.side_choices().is_empty());
    let keys: Vec<Line> = keys.map(|(key, what)| field(app, key, what)).collect();
    let marked = pin_worth_marking(app.header.new_entries_are_pinned);
    let legend: Vec<Vec<Span>> = LEGEND
        .into_iter()
        .filter(|(icon, _)| !matches!(icon, Icon::Pinned | Icon::Unpinned) || *icon == marked)
        .map(|(icon, what)| (icons.icon(icon), what))
        .filter(|(icon, what)| !icon.is_empty() && icon != what)
        .map(|(icon, what)| {
            let gap = " ".repeat(6usize.saturating_sub(Span::raw(icon).width()));

            vec![Span::raw(format!(" {icon}{gap}")), Span::raw(what)]
        })
        .collect();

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
    let lines = help_lines(app, area.width >= 72);
    let Some(Page::Help { scroll }) = app.page_mut() else {
        return;
    };
    *scroll = scrolled(frame, area, lines, *scroll);
}
