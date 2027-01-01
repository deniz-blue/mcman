use ratatui::{
    layout::{Constraint, Layout, Position, Rect},
    style::{Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Paragraph, Wrap},
    Frame,
};
use tui_input::Input;

use crate::{
    app::{
        pages::{AddPage, SearchView},
        ui::Ui,
        App, Page,
    },
    art,
    icons::{Icon, IconSet},
    pictures::{Held, PictureKey},
};

pub(crate) mod add_menu;
mod column;
pub(crate) mod command_palette;
mod controls;
mod crumbs;
pub(crate) mod diff_page;
pub(crate) mod entry_page;
pub(crate) mod footer;
pub(crate) mod list;
mod panel;
pub(crate) mod play;
pub(crate) mod popup;
pub(crate) mod project;
pub(crate) mod results;
pub(crate) mod save_as;
mod spinner;
pub(crate) mod suggestions;
pub(crate) mod tab_strip;
pub(crate) mod text;
mod thumbnail;
pub(crate) mod tree;
pub(crate) mod tree_layout;
mod value_menu;

use tree::version_style;
pub(crate) use tree::{addon_icon, contents_of, icons_of};

const STATUS_ROWS: usize = 4;

pub(crate) fn below(area: Rect, rows: u16) -> Rect {
    let rows = rows.min(area.height);

    Rect {
        y: area.y + rows,
        height: area.height - rows,
        ..area
    }
}

pub(crate) fn counted(count: usize, noun: &str) -> String {
    match count {
        1 => format!("1 {noun}"),
        _ => format!("{count} {noun}s"),
    }
}

pub(crate) fn shortened_count(count: u64) -> String {
    match count {
        0..1_000 => count.to_string(),
        1_000..1_000_000 => format!("{}k", count / 1_000),
        _ => format!("{:.1}M", count as f64 / 1_000_000.0),
    }
}

pub(crate) fn wrapped_keeping_indent(text: impl Into<Text<'static>>) -> Paragraph<'static> {
    Paragraph::new(text).wrap(Wrap { trim: false })
}

pub(crate) fn wrapped_rows(paragraph: &Paragraph, width: u16) -> u16 {
    u16::try_from(paragraph.line_count(width)).unwrap_or(u16::MAX)
}

pub(crate) fn bold() -> Style {
    Style::new().add_modifier(Modifier::BOLD)
}

pub(crate) fn tinted(ui: &Ui, icon: Icon) -> Style {
    icon.text_tint()
        .map(|color| ui.colors.tint(color))
        .unwrap_or_default()
}

pub(crate) fn minecraft_mark(ui: &Ui) -> Vec<Span<'static>> {
    let icons = ui.icons();
    if !icons.has_pictures() {
        return Vec::new();
    }
    let block = icons.icon(Icon::MinecraftPlatform);

    vec![
        Span::styled(block, tinted(ui, Icon::MinecraftPlatform)),
        Span::raw(" "),
    ]
}

pub(crate) fn after_icon(ui: &Ui, icon: Icon, text: &str) -> Vec<Span<'static>> {
    after_icons(ui, [icon], text)
}

pub(crate) fn after_icons(
    ui: &Ui,
    icons: impl IntoIterator<Item = Icon>,
    text: &str,
) -> Vec<Span<'static>> {
    let mut spans: Vec<Span> = icons
        .into_iter()
        .map(|icon| (icon, ui.icons().icon(icon)))
        .filter(|(_, drawn)| !drawn.is_empty())
        .flat_map(|(icon, drawn)| [Span::styled(drawn, tinted(ui, icon)), Span::raw(" ")])
        .collect();
    spans.push(Span::raw(text.to_owned()));

    spans
}

pub(crate) fn draw_beside_a_name(frame: &mut Frame, x: u16, y: u16, ui: &mut Ui, key: &PictureKey) {
    ui.pictures.want(key);
    if let Some(Held::Ready(picture)) = ui.pictures.get(key) {
        art::stamp(frame, x, y, picture);
    }
}

fn wrapped(line: Line<'static>) -> Paragraph<'static> {
    Paragraph::new(breaking_after_slashes(line)).wrap(Wrap { trim: true })
}

fn breaking_after_slashes(mut line: Line<'static>) -> Line<'static> {
    for span in &mut line.spans {
        if span.content.contains('/') {
            let breakable = span.content.replace('/', "/\u{200b}");
            span.content = breakable.replace("/\u{200b}/", "//").into();
        }
    }

    line
}

pub(crate) fn text_field(
    frame: &mut Frame,
    area: Rect,
    input: &Input,
    placeholder: Span,
    style: Style,
) -> Position {
    let skipped = input.visual_scroll(usize::from(area.width.saturating_sub(1)));
    let shown = match input.value() {
        "" => placeholder,
        value => Span::styled(value, style),
    };
    let across = u16::try_from(skipped).unwrap_or(u16::MAX);
    frame.render_widget(Paragraph::new(Line::from(shown)).scroll((0, across)), area);
    let cursor = input.visual_cursor().saturating_sub(skipped);

    Position::new(
        area.x
            .saturating_add(u16::try_from(cursor).unwrap_or(u16::MAX)),
        area.y,
    )
}

pub(crate) fn rule(frame: &mut Frame, area: Rect, ui: &Ui) {
    let line = match ui.icons() {
        IconSet::Plain => "-",
        _ => "─",
    };
    frame.render_widget(
        Line::styled(line.repeat(usize::from(area.width)), ui.colors.dim),
        area,
    );
}

pub fn draw(frame: &mut Frame, app: &mut App) {
    app.ui.drawn.hits.clear();
    let width = frame.area().width;
    app.ui.fit_to(width);
    let status = footer::status(app);
    let most_status_rows = match status.as_ref().map(|text| text.lines.len()) {
        Some(2..) => usize::from(frame.area().height) / 2,
        _ => STATUS_ROWS,
    };
    let status = status.map(|text| Paragraph::new(text).wrap(Wrap { trim: false }));
    let status_height = status
        .as_ref()
        .map_or(0, |status| status.line_count(width).min(most_status_rows));
    app.ui.drawn.page_can_scroll = true;
    let most_hint_rows = footer::rows(app, width).len();
    let [header, under_header, body, message, keys] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(status_height as u16),
        Constraint::Length(most_hint_rows as u16),
    ])
    .areas(frame.area());

    app.ui.drawn.page_rows = usize::from(body.height).saturating_sub(1).max(1);
    crumbs::draw(frame, header, app);
    rule(frame, under_header, &app.ui);
    app.ui.drawn.page_can_scroll = false;
    draw_page(frame, body, app);
    value_menu::draw(frame, body, app);
    if let Some(status) = status {
        frame.render_widget(status, message);
    }
    let hints = footer::rows(app, width);
    footer::draw(frame, keys, app, hints);
    art::overlay(frame, app);
}

fn draw_search_beside_a_page(frame: &mut Frame, body: Rect, app: &mut App) {
    let width = app.columns_of_the_page();
    let [results, edge, page] = Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Length(width.saturating_sub(1)),
    ])
    .areas(body);
    app.ui.drawn.sides_of_the_search = Some((results, page));
    let has_keys = matches!(app.page(), Some(Page::Add(_)));
    if let Some(add) = AddPage::among(&app.pages) {
        let view = SearchView {
            page: add,
            pack: &app.pack,
            has_keys,
        };
        view.draw(frame, results, &mut app.ui);
    }
    upright_rule(frame, edge, app);
    if app.project().is_some() {
        project::draw(frame, page, app);
    }
}

fn draw_page(frame: &mut Frame, body: Rect, app: &mut App) {
    app.ui.drawn.panel_from = None;
    app.ui.drawn.sides_of_the_search = None;
    if app.has_room_beside_the_results() {
        return draw_search_beside_a_page(frame, body, app);
    }
    if !app.has_panel() {
        return draw_full_page(frame, body, app);
    }
    let width = app.ui.drawn.panel_columns();
    let [tree, edge, side] = Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Length(width),
    ])
    .areas(body);
    app.ui.drawn.panel_from = Some(edge.x);
    tree_layout::draw(frame, tree, app);
    upright_rule(frame, edge, app);
    panel::draw(frame, below(side, 1), app);
}

fn upright_rule(frame: &mut Frame, area: Rect, app: &App) {
    let line = match app.ui.icons() {
        IconSet::Plain => "|",
        _ => "│",
    };
    let lines = vec![Line::raw(line); usize::from(area.height)];
    frame.render_widget(Paragraph::new(lines).style(app.ui.colors.dim), area);
}

fn draw_full_page(frame: &mut Frame, body: Rect, app: &mut App) {
    let shown = app.shown_page_mut();
    let left_to_the_app = shown.page.draw(frame, body, shown.pack, shown.ui);
    if let Some(draw) = left_to_the_app {
        draw(frame, body, app);
    }
}
