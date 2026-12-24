use mcman_edit::Entry;
use mcman_ops::editing::FilePreview;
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
    app::{replies::lines_about, App, Page, Preview},
    diff::{self, LineKind},
    hits::Target,
    icons::Icon,
    view::{
        bold,
        list::{self, Item},
        tinted,
        tree::pin_worth_marking,
    },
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

fn scrolled(frame: &mut Frame, area: Rect, lines: Vec<Line<'static>>, scroll: u16) -> u16 {
    let area = area.inner(Margin::new(1, 0));
    let text = Paragraph::new(lines).wrap(Wrap { trim: false });
    let last = u16::try_from(last_scroll(&text, area)).unwrap_or(u16::MAX);
    let scroll = scroll.min(last);
    frame.render_widget(text.scroll((scroll, 0)), area);

    scroll
}

fn problem_line(app: &App, problem: &str) -> Line<'static> {
    let marked = app.icons().before(Icon::Error, problem);

    Line::styled(marked, app.colors.bad)
}

fn detail_lines(app: &App, entry: &Entry) -> Vec<Line<'static>> {
    let mut lines = vec![Line::styled(app.title(entry), bold())];
    lines.extend(
        entry
            .problem
            .iter()
            .map(|problem| problem_line(app, problem)),
    );
    let page = app
        .description(entry)
        .and_then(|description| description.page());

    if let Some(page) = page {
        lines.push(field(app, "page", page.as_str()));
    }
    if entry.problem.is_none() {
        let side = entry.side.own.or(entry.side.inherited);
        lines.push(field(app, "side", side.unwrap_or(Side::Both).name()));
    }
    for (label, value) in &entry.details {
        lines.push(field(app, label, value));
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
        .add(button, Target::Key(KeyEvent::from(KeyCode::Enter)));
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
    let area = match is_text {
        true => draw_open_in_editor(frame, area, app),
        false => area,
    };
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
        .flat_map(|problem| {
            let about = lines_about(problem, usize::MAX);
            about.into_iter().chain([String::new()])
        })
        .map(|line| (LineKind::Removed, line))
        .collect();
    lines.extend(diff::lines(&plan.changes, &root));
    let text: Vec<Line> = lines
        .into_iter()
        .map(|(kind, line)| {
            let style = match kind {
                LineKind::File => bold(),
                LineKind::Hunk => colors.dim,
                LineKind::Added => colors.good,
                LineKind::Removed => colors.dim,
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
            let name = side.map_or("inherit", |side| side.name()).to_owned();

            Item::choice(index, name)
        })
        .collect();

    list::draw(frame, area, app, items, selected);
}

const KEYS: [(&str, &str); 26] = [
    ("up down", "move"),
    ("right left", "unfold, fold"),
    ("enter", "unfold, or open"),
    ("e tab", "edit the row"),
    ("p b", "play, build a target"),
    ("K", "kill the game"),
    ("a", "add here"),
    ("del", "remove"),
    ("F2", "rename"),
    ("alt+up/down", "move the row"),
    ("ctrl+s", "save"),
    ("ctrl+z", "undo"),
    ("/", "find"),
    ("esc", "back"),
    ("A", "add an addon"),
    ("+ d r w", "as a del F2 ctrl+s"),
    ("m", "carry a row far"),
    ("space", "mark rows"),
    ("o", "open a mod's web page"),
    ("alt+enter", "add without opening"),
    ("ctrl+t", "where to add"),
    ("j k h l", "as the arrows"),
    (",", "settings"),
    ("q", "quit"),
    ("click", "choose a row, arrow folds"),
    ("twice", "as enter"),
];

const LEGEND: [(Icon, &str); 17] = [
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
    (Icon::Pinned, "pinned"),
    (Icon::Unpinned, "not pinned"),
    (Icon::Unsaved, "unsaved"),
    (Icon::GitHub, "use github"),
    (Icon::Url, "use download"),
];

fn help_lines(app: &App, two_columns: bool) -> Vec<Line<'static>> {
    let icons = app.icons();
    let keys: Vec<Line> = KEYS
        .into_iter()
        .map(|(key, what)| {
            Line::from(vec![
                Span::styled(format!("{key:<13}"), app.colors.dim),
                Span::raw(what),
            ])
        })
        .collect();
    let marked = pin_worth_marking(app.header.new_entries_are_pinned);
    let letters = [
        (Span::styled("C", app.colors.dim), "client only"),
        (Span::styled("S", app.colors.dim), "server only"),
    ];
    let drawn = LEGEND
        .into_iter()
        .filter(|(icon, _)| !matches!(icon, Icon::Pinned | Icon::Unpinned) || *icon == marked)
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
    *scroll = scrolled(frame, area, lines, *scroll);
}
