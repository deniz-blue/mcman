use mcman_check::finding::Severity;
use mcman_edit::{Entry, OnDisk};
use mcman_editing::disk::FilePreview;
use mcman_types::Side;
use ratatui::{
    crossterm::event::{KeyCode, KeyEvent},
    layout::{Margin, Rect},
    style::Style,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};

use crate::{
    app::{commands::COMMANDS, readable_size, replies::lines_about, App, Page, Preview},
    diff::{self, LineKind},
    hits::ClickTarget,
    icons::Icon,
    view::{bold, tinted},
};

fn field(app: &App, label: &str, value: &str) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{label:<11}"), app.colors.dim),
        Span::raw(value.to_owned()),
    ])
}

fn last_scroll(text: &Paragraph, area: Rect) -> usize {
    text.line_count(area.width)
        .saturating_sub(usize::from(area.height))
}

pub(crate) struct Scrolled {
    pub(crate) to: u16,
    pub(crate) can_scroll: bool,
}

pub(crate) fn scrolled(
    frame: &mut Frame,
    area: Rect,
    lines: Vec<Line<'static>>,
    scroll: u16,
) -> Scrolled {
    let area = area.inner(Margin::new(1, 0));
    let text = Paragraph::new(lines).wrap(Wrap { trim: false });
    let last = u16::try_from(last_scroll(&text, area)).unwrap_or(u16::MAX);
    let to = scroll.min(last);
    frame.render_widget(text.scroll((to, 0)), area);

    Scrolled {
        to,
        can_scroll: last > 0,
    }
}

fn problem_line(app: &App, problem: &str) -> Line<'static> {
    let marked = app.icons().before(Icon::Error, problem);

    Line::styled(marked, app.colors.bad)
}

fn detail_lines(app: &App, entry: &Entry) -> Vec<Line<'static>> {
    let mut lines = vec![Line::styled(app.title(entry), bold())];
    lines.extend(
        app.problem_of(entry)
            .iter()
            .map(|problem| problem_line(app, problem)),
    );
    let page = app
        .description(entry)
        .and_then(|description| description.page.clone());

    if let Some(page) = page {
        lines.push(field(app, "page", page.as_str()));
    }
    if entry.problem.is_none() && !app.document.side_choices().is_empty() {
        let side = Entry::effective_side(&app.entries, &entry.id);
        lines.push(field(app, "side", side.unwrap_or(Side::Both).name()));
    }
    for (label, value) in app.details_of(entry) {
        lines.push(field(app, label, &value));
    }
    if let Some(found) = &entry.on_disk {
        lines.push(field(app, "on disk", &found.path().display().to_string()));
        if let OnDisk::File {
            size: Some(size), ..
        } = found
        {
            lines.push(match size {
                Ok(size) => field(app, "size", &readable_size(*size)),
                Err(problem) => field(app, "problem", problem),
            });
        }
    }
    let needed = app.needed_by(entry);
    if !needed.is_empty() {
        lines.push(field(app, "needed by", &needed.join(", ")));
    }

    lines
}

pub fn details_without_title(frame: &mut Frame, area: Rect, app: &mut App, entry: &Entry) {
    let lines = detail_lines(app, entry).into_iter().skip(1).collect();
    scrolled(frame, area, lines, 0);
}

pub fn details(frame: &mut Frame, area: Rect, app: &mut App) {
    let Page::Details(details) = app.page() else {
        return;
    };
    let Some(entry) = Entry::find(&app.entries, &details.id) else {
        return;
    };
    let lines = detail_lines(app, &entry);
    if let Some(Page::Details(details)) = app.page_mut() {
        let drawn = scrolled(frame, area, lines, details.scroll);
        details.scroll = drawn.to;
        app.page_can_scroll = drawn.can_scroll;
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
        Line::styled(shown.display().to_string(), bold()),
        Line::default(),
    ];

    match &preview.content {
        None => lines.push(Line::styled(app.icons().icon(Icon::Busy), app.colors.dim)),
        Some(Err(error)) => lines.push(Line::styled(
            app.icons().before(Icon::Error, error),
            app.colors.bad,
        )),
        Some(Ok(FilePreview::Jar(fields))) => {
            lines.extend(fields.iter().map(|(label, value)| field(app, label, value)));
        }
        Some(Ok(FilePreview::Binary { size })) => {
            lines.push(Line::styled(
                format!("not text, {size} bytes"),
                app.colors.dim,
            ));
        }
        Some(Ok(FilePreview::Text { text, is_cut })) => {
            lines.extend(
                text.lines()
                    .map(|line| Line::raw(line.replace('\t', "    "))),
            );
            if *is_cut {
                lines.push(Line::styled("only the first 64 kB", app.colors.dim));
            }
        }
    }

    lines
}

fn draw_open_in_editor(frame: &mut Frame, area: Rect, app: &mut App) -> Rect {
    let row = Rect {
        height: 1.min(area.height),
        ..area
    };
    let words = Line::styled(" open in editor ", app.colors.selected);
    let button = Rect {
        width: u16::try_from(words.width())
            .unwrap_or(row.width)
            .min(row.width),
        ..row
    };
    app.hits
        .add(button, ClickTarget::Key(KeyEvent::from(KeyCode::Enter)));
    frame.render_widget(words, button);

    Rect {
        y: area.y + 2.min(area.height),
        height: area.height.saturating_sub(2),
        ..area
    }
}

pub fn preview(frame: &mut Frame, area: Rect, app: &mut App) {
    let lines = preview_lines(app);
    let is_text = matches!(
        app.page(),
        Page::Preview(Preview {
            content: Some(Ok(FilePreview::Text { .. })),
            ..
        })
    );
    let area = if is_text {
        draw_open_in_editor(frame, area, app)
    } else {
        area
    };
    if let Some(Page::Preview(preview)) = app.page_mut() {
        preview.scroll = scrolled(frame, area, lines, preview.scroll).to;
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
        .flat_map(|problem| {
            let about = lines_about(problem, usize::MAX);
            about.into_iter().chain([String::new()])
        })
        .map(|line| (LineKind::Removed, line))
        .collect();
    lines.extend(diff::lines(&plan.changes, &root));
    let width = usize::from(area.width);
    let text: Vec<Line> = lines
        .into_iter()
        .flat_map(|(kind, line)| {
            let style = match kind {
                LineKind::File => bold(),
                LineKind::Hunk | LineKind::Removed => colors.dim,
                LineKind::Added => colors.good,
                LineKind::Same => Style::new(),
            };

            diff::rows_repeating_marker(&line, width)
                .into_iter()
                .map(move |row| Line::styled(row, style))
        })
        .collect();

    let text = Paragraph::new(text).wrap(Wrap { trim: false });
    let last = last_scroll(&text, area);
    *scroll = (*scroll).min(last);
    let from = u16::try_from(*scroll).unwrap_or(u16::MAX);
    app.page_can_scroll = last > 0;

    frame.render_widget(text.scroll((from, 0)), area);
}

const KEYS_BEFORE_THE_COMMANDS: [(&str, &str); 5] = [
    ("up down", "choose a row"),
    ("right left", "unfold, fold"),
    ("enter", "unfold, or open"),
    ("esc", "back"),
    (": ctrl+p", "commands"),
];

const KEYS_AFTER_THE_COMMANDS: [(&str, &str); 7] = [
    ("j k h l", "as the arrows"),
    ("K", "kill the game"),
    ("o", "open a mod's web page"),
    ("alt+enter", "add without opening"),
    ("ctrl+t", "where to add"),
    ("click", "choose a row, arrow folds"),
    ("twice", "as enter"),
];

fn listed_keys() -> Vec<(String, String)> {
    let written = |(key, what): (&str, &str)| (key.to_owned(), what.to_owned());
    let of_commands = COMMANDS
        .iter()
        .filter(|command| !command.shortcuts.is_empty())
        .map(|command| {
            let shown: Vec<&str> = command
                .shortcuts
                .iter()
                .map(|shortcut| shortcut.shown)
                .collect();

            (shown.join(" "), command.name.to_lowercase())
        });

    KEYS_BEFORE_THE_COMMANDS
        .into_iter()
        .map(written)
        .chain(of_commands)
        .chain(KEYS_AFTER_THE_COMMANDS.into_iter().map(written))
        .collect()
}

const LEGEND: [(Icon, &str); 16] = [
    (Icon::Pack, "the pack"),
    (Icon::Platform, "platform"),
    (Icon::Target, "target"),
    (Icon::Include, "include"),
    (Icon::FolderClosed, "dir"),
    (Icon::Guide, "on disk, inside use folder"),
    (Icon::Group, "group"),
    (Icon::Box, "use, package"),
    (Icon::Config, "config file"),
    (Icon::Overwrite, "overwrites on update"),
    (Icon::Keep, "keeps the player's file"),
    (Icon::Newer, "newer version"),
    (Icon::Unsaved, "unsaved"),
    (Icon::GitHub, "use github"),
    (Icon::Url, "use download"),
    (Icon::Git, "use git"),
];

fn help_lines(app: &App, two_columns: bool) -> Vec<Line<'static>> {
    let icons = app.icons();
    let keys: Vec<Line> = listed_keys()
        .into_iter()
        .map(|(key, what)| {
            Line::from(vec![
                Span::styled(format!("{key:<13}"), app.colors.dim),
                Span::raw(what),
            ])
        })
        .collect();
    let letters = [
        (Span::styled("C", app.colors.dim), "client only"),
        (Span::styled("S", app.colors.dim), "server only"),
    ];
    let drawn = LEGEND
        .into_iter()
        .map(|(icon, what)| (icon, icons.icon(icon), what))
        .filter(|(_, drawn, what)| !drawn.is_empty() && drawn != what)
        .map(|(icon, drawn, what)| (Span::styled(drawn, tinted(app, icon)), what));
    let marks: Vec<(Span, &str)> = drawn.chain(letters).collect();
    let widest = marks.iter().map(|(mark, _)| mark.width()).max();
    let column = widest.map_or(0, |widest| widest + 1).max(6);
    let legend: Vec<Vec<Span>> = marks
        .into_iter()
        .map(|(mark, what)| {
            let gap = " ".repeat(column - mark.width());

            vec![mark, Span::raw(gap), Span::raw(what)]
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
    let drawn = scrolled(frame, area, lines, *scroll);
    *scroll = drawn.to;
    app.page_can_scroll = drawn.can_scroll;
}

pub fn findings(frame: &mut Frame, area: Rect, app: &mut App) {
    let colors = app.colors;
    let Some(Page::Findings { summary, scroll }) = app.page_mut() else {
        return;
    };
    let mut lines = Vec::new();
    for group in &summary.groups {
        lines.push(Line::styled(group.targets.join(", "), bold()));
        for (severity, finding) in &group.findings {
            let style = match severity {
                Severity::Error => colors.bad,
                Severity::Warning => colors.accent,
            };
            lines.push(Line::from(vec![
                Span::styled(format!("  {:<9}", severity.name()), style),
                Span::raw(finding.clone()),
            ]));
        }
        lines.push(Line::default());
    }
    lines.push(Line::styled(summary.counts(), colors.dim));
    let drawn = scrolled(frame, area, lines, *scroll);
    *scroll = drawn.to;
    app.page_can_scroll = drawn.can_scroll;
}
