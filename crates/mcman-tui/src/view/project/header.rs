use mcman_ops::editing::{Need, ProjectPage, Support};
use ratatui::{
    crossterm::event::{KeyCode, KeyEvent},
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{App, Needed, ProjectView, Tab},
    hits::Target,
    icons::Icon,
    pictures::{Fill, PictureKey},
    view::{bold, project::picture},
};

const ICON_ROWS: u16 = 4;
const GAP: u16 = 2;
const MOST_AUTHORS: usize = 3;

pub fn count_of(count: u64) -> String {
    match count {
        0..1_000 => count.to_string(),
        1_000..1_000_000 => format!("{}k", count / 1_000),
        _ => format!("{:.1}M", count as f64 / 1_000_000.0),
    }
}

fn icon_columns(app: &App) -> u16 {
    let (width, height) = app.pictures.cell();

    (ICON_ROWS * height).div_ceil(width)
}

fn authors(page: &ProjectPage) -> Option<String> {
    let named = page.authors.iter().take(MOST_AUTHORS).cloned();
    let names = named.collect::<Vec<_>>().join(", ");

    match page.authors.len().saturating_sub(MOST_AUTHORS) {
        0 => (!names.is_empty()).then_some(names),
        more => Some(format!("{names} +{more}")),
    }
}

fn support_word(support: Support) -> &'static str {
    match support {
        Support::Required => "required",
        Support::Optional => "optional",
        Support::Unsupported => "unsupported",
    }
}

fn stats(app: &App, page: &ProjectPage) -> Line<'static> {
    let icons = app.icons();
    let downloads = page
        .downloads
        .map(|count| icons.before(Icon::Downloads, &count_of(count)));
    let follows = page
        .follows
        .map(|count| icons.before(Icon::Follows, &count_of(count)));
    let licence = page.licence.as_ref().map(|licence| licence.name.clone());
    let parts = [authors(page), downloads, follows, licence];

    Line::styled(
        parts
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("  ·  "),
        app.colors.dim,
    )
}

fn sides_and_categories(app: &App, page: &ProjectPage) -> Line<'static> {
    let icons = app.icons();
    let side = |icon, name: &str, support: Option<Support>| {
        let word = support_word(support?);

        Some(icons.before(icon, &format!("{name} {word}")))
    };
    let mut parts: Vec<String> = [
        side(Icon::Client, "client", page.client),
        side(Icon::Server, "server", page.server),
    ]
    .into_iter()
    .flatten()
    .collect();
    if !page.categories.is_empty() {
        parts.push(page.categories.join(", "));
    }

    Line::from(parts.join("  ·  "))
}

fn about_lines(app: &App, view: &ProjectView) -> Vec<Line<'static>> {
    let Some(page) = view.loaded() else {
        let title = Line::styled(view.title.clone(), bold());
        let waiting = view
            .page
            .is_none()
            .then(|| Line::styled("⏳", app.colors.dim));

        return std::iter::once(title).chain(waiting).collect();
    };

    vec![
        Line::styled(
            page.title.clone(),
            app.colors.accent.add_modifier(Modifier::BOLD),
        ),
        Line::from(page.summary.clone()),
        stats(app, page),
        sides_and_categories(app, page),
    ]
}

struct Button {
    words: String,
    target: Target,
    style: Style,
}

fn key_button(words: String, code: KeyCode, style: Style) -> Button {
    Button {
        words,
        target: Target::Key(KeyEvent::from(code)),
        style,
    }
}

fn actions(app: &App, view: &ProjectView) -> Vec<Button> {
    let Some(page) = view.loaded() else {
        return Vec::new();
    };
    let icons = app.icons();
    let button = app.colors.selected.add_modifier(Modifier::BOLD);
    let mut buttons = Vec::new();

    match app.entry_shown(view) {
        None => buttons.push(key_button(
            format!(" {} ", icons.before(Icon::Add, "add")),
            KeyCode::Char('a'),
            button,
        )),
        Some(entry) => {
            let held = app.number_held(view, &entry);
            buttons.push(Button {
                words: icons.before(Icon::Done, &held),
                target: Target::Tab(Tab::Versions),
                style: app.colors.good,
            });
            if let Some(release) = app.newer(&entry).filter(|_| entry.actions.update) {
                let words = icons.before(Icon::Update, &release.version_number);
                buttons.push(key_button(format!(" {words} "), KeyCode::Char('u'), button));
            }
            if entry.actions.remove {
                let words = format!(" {} ", icons.icon(Icon::Remove).trim_end());
                buttons.push(key_button(words, KeyCode::Char('d'), button));
            }
        }
    }
    let link = app.colors.accent.add_modifier(Modifier::UNDERLINED);
    buttons.extend(page.links.iter().map(|page_link| Button {
        words: page_link.label.clone(),
        target: Target::Link(page_link.url.clone()),
        style: link,
    }));

    buttons
}

fn draw_buttons(frame: &mut Frame, area: Rect, app: &mut App, buttons: Vec<Button>) -> u16 {
    let (mut x, mut y) = (area.x, area.y);

    for button in buttons {
        let width = button.words.width() as u16;
        if x > area.x && x + width > area.right() {
            (x, y) = (area.x, y + 1);
        }
        let place = Rect::new(x, y, width, 1).intersection(area);
        let hovered = app.pointer.is_some_and(|pointer| place.contains(pointer));
        let style = match hovered {
            true => button.style.add_modifier(Modifier::UNDERLINED),
            false => button.style,
        };
        app.hits.add(place, button.target);
        frame.render_widget(Span::styled(button.words, style), place);
        x += width + GAP;
    }

    y + 1 - area.y
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) -> u16 {
    let Some(view) = app.project() else {
        return 0;
    };
    let lines = about_lines(app, view);
    let buttons = actions(app, view);
    let url = view.loaded().and_then(|page| page.icon.clone());
    let columns = icon_columns(app);
    let key = url
        .filter(|_| app.pictures.are_shown())
        .map(|url| PictureKey {
            url,
            columns,
            rows: ICON_ROWS,
            fill: Fill::Grow,
        });
    let indent = match key {
        Some(_) => columns + GAP,
        None => 0,
    };
    let text = Paragraph::new(lines).wrap(Wrap { trim: true });
    let text_area = Rect {
        x: area.x + indent.min(area.width),
        width: area.width.saturating_sub(indent),
        ..area
    };
    let text_rows = text.line_count(text_area.width.max(1)) as u16;
    let top_rows = match key {
        Some(_) => text_rows.max(ICON_ROWS),
        None => text_rows,
    };
    frame.render_widget(text, text_area);
    if let Some(key) = key {
        app.pictures.want(&key);
        let place = Rect::new(area.x, area.y, columns, ICON_ROWS).intersection(area);
        picture::draw(frame, place, 0, app, &key, "");
    }
    if buttons.is_empty() {
        return top_rows;
    }
    let under = Rect {
        y: area.y + (top_rows + 1).min(area.height),
        height: area.height.saturating_sub(top_rows + 1),
        ..area
    };
    let button_rows = draw_buttons(frame, under, app, buttons);

    top_rows + 1 + button_rows + 1
}

fn tab_name(app: &App, view: &ProjectView, tab: Tab) -> String {
    let page = view.loaded();
    let count = |count: Option<usize>| count.unwrap_or_default();

    match tab {
        Tab::About => "About".to_owned(),
        Tab::Gallery => format!("Gallery {}", count(page.map(|page| page.gallery.len()))),
        Tab::Versions => format!("Versions {}", count(page.map(|page| page.releases.len()))),
        Tab::Needs => {
            let needed = app.needed(view);
            let needing = needed
                .iter()
                .filter(|needed| matches!(needed, Needed::NeededBy(..)))
                .count();
            let required = needed
                .iter()
                .filter(|needed| {
                    matches!(needed, Needed::Dependency(wanted) if wanted.need == Need::Required)
                })
                .count();

            match (needed.len() - needing, needing) {
                (0, needing) => format!("Needed by {needing}"),
                (_, 0) if required > 0 => format!("Needs {required}"),
                (dependencies, 0) => format!("Works with {dependencies}"),
                _ => "Dependencies".to_owned(),
            }
        }
    }
}

pub fn tabs(frame: &mut Frame, area: Rect, app: &mut App) -> u16 {
    let Some(view) = app.project() else {
        return 0;
    };
    let tabs = app.tabs(view);
    if tabs.len() < 2 || area.height == 0 {
        return 0;
    }
    let buttons = tabs
        .into_iter()
        .map(|tab| Button {
            words: format!(" {} ", tab_name(app, view, tab)),
            style: match tab == view.tab {
                true => app.colors.selected.add_modifier(Modifier::BOLD),
                false => app.colors.dim,
            },
            target: Target::Tab(tab),
        })
        .collect();

    draw_buttons(frame, area, app, buttons)
}
