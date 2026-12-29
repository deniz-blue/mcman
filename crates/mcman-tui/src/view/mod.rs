use ratatui::{
    layout::{Constraint, Layout, Position, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};
use tui_input::Input;

use crate::{
    app::{App, Page},
    art,
    icons::{Icon, IconSet},
    pictures::{Held, PictureKey},
};

mod add_menu;
mod column;
mod commands;
mod confirm;
mod controls;
mod crumbs;
mod entry_page;
mod footer;
mod list;
mod pages;
mod panel;
mod pick;
mod play;
mod popup;
mod project;
mod results;
mod save_as;
mod settings;
mod spinner;
mod suggestions;
mod tab_strip;
mod thumbnail;
mod tree;
mod tree_layout;
mod value_menu;

pub(crate) use project::columns_of_the_body;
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

pub(crate) fn bold() -> Style {
    Style::new().add_modifier(Modifier::BOLD)
}

pub(crate) fn tinted(app: &App, icon: Icon) -> Style {
    art::tint_of(icon)
        .map(|ink| app.colors.tint(ink))
        .unwrap_or_default()
}

pub(crate) fn minecraft_mark(app: &App) -> Vec<Span<'static>> {
    let icons = app.icons();
    if !icons.has_pictures() {
        return Vec::new();
    }
    let block = icons.icon(Icon::MinecraftPlatform);

    vec![
        Span::styled(block, tinted(app, Icon::MinecraftPlatform)),
        Span::raw(" "),
    ]
}

pub(crate) fn after_icon(app: &App, icon: Icon, text: &str) -> Vec<Span<'static>> {
    after_icons(app, [icon], text)
}

pub(crate) fn after_icons(
    app: &App,
    icons: impl IntoIterator<Item = Icon>,
    text: &str,
) -> Vec<Span<'static>> {
    let mut spans: Vec<Span> = icons
        .into_iter()
        .map(|icon| (icon, app.icons().icon(icon)))
        .filter(|(_, drawn)| !drawn.is_empty())
        .flat_map(|(icon, drawn)| [Span::styled(drawn, tinted(app, icon)), Span::raw(" ")])
        .collect();
    spans.push(Span::raw(text.to_owned()));

    spans
}

pub(crate) fn draw_beside_a_name(
    frame: &mut Frame,
    x: u16,
    y: u16,
    app: &mut App,
    key: &PictureKey,
) {
    app.pictures.want(key);
    if let Some(Held::Ready(picture)) = app.pictures.get(key) {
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

pub(crate) fn rule(frame: &mut Frame, area: Rect, app: &App) {
    let line = match app.icons() {
        IconSet::Plain => "-",
        _ => "─",
    };
    frame.render_widget(
        Line::styled(line.repeat(usize::from(area.width)), app.colors.dim),
        area,
    );
}

pub fn draw(frame: &mut Frame, app: &mut App) {
    app.hits.clear();
    let width = frame.area().width;
    app.fit_to(width);
    let status = footer::status(app);
    let most_status_rows = match status.as_ref().map(|text| text.lines.len()) {
        Some(2..) => usize::from(frame.area().height) / 2,
        _ => STATUS_ROWS,
    };
    let status = status.map(|text| Paragraph::new(text).wrap(Wrap { trim: false }));
    let status_height = status
        .as_ref()
        .map_or(0, |status| status.line_count(width).min(most_status_rows));
    app.page_can_scroll = true;
    let most_hint_rows = footer::rows(app, width).len();
    let [header, under_header, body, message, keys] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(status_height as u16),
        Constraint::Length(most_hint_rows as u16),
    ])
    .areas(frame.area());

    app.page_rows = usize::from(body.height).saturating_sub(1).max(1);
    crumbs::draw(frame, header, app);
    rule(frame, under_header, app);
    app.page_can_scroll = false;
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
    app.sides_of_the_search = Some((results, page));
    results::add(frame, results, app);
    upright_rule(frame, edge, app);
    if app.project().is_some() {
        project::draw(frame, page, app);
    }
}

fn draw_page(frame: &mut Frame, body: Rect, app: &mut App) {
    app.panel_from = None;
    app.sides_of_the_search = None;
    if app.has_room_beside_the_results() {
        return draw_search_beside_a_page(frame, body, app);
    }
    if !app.has_panel() {
        return draw_full_page(frame, body, app);
    }
    let width = app.panel_columns();
    let [tree, edge, side] = Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Length(width),
    ])
    .areas(body);
    app.panel_from = Some(edge.x);
    tree_layout::draw(frame, tree, app);
    upright_rule(frame, edge, app);
    panel::draw(frame, below(side, 1), app);
}

fn upright_rule(frame: &mut Frame, area: Rect, app: &App) {
    let line = match app.icons() {
        IconSet::Plain => "|",
        _ => "│",
    };
    let lines = vec![Line::raw(line); usize::from(area.height)];
    frame.render_widget(Paragraph::new(lines).style(app.colors.dim), area);
}

fn draw_full_page(frame: &mut Frame, body: Rect, app: &mut App) {
    match app.page() {
        Page::Tree | Page::AddMenu(_) | Page::Naming(_) | Page::Commands(_) => {
            tree_layout::draw(frame, body, app);
        }
        Page::Findings { .. } => pages::findings(frame, body, app),
        Page::Details(_) => pages::details(frame, body, app),
        Page::Entry(_) => entry_page::draw(frame, body, app),
        Page::Pick(_) => pick::draw(frame, body, app),
        Page::Play(_) => play::draw(frame, body, app, false),
        Page::Project(_) => project::draw(frame, body, app),
        Page::Preview(_) => pages::preview(frame, body, app),
        Page::Add(_) => results::add(frame, body, app),
        Page::Choose(_) => results::choose(frame, body, app),
        Page::Confirm(_) => confirm::draw(frame, body, app),
        Page::Destination { .. } => confirm::destinations(frame, body, app),
        Page::Diff { .. } => pages::diff(frame, body, app),
        Page::Help { .. } => pages::help(frame, body, app),
        Page::Settings { .. } => settings::draw(frame, body, app),
        Page::Choice { .. } => settings::choice(frame, body, app),
        Page::SaveAs(_) => save_as::draw(frame, body, app),
    }
}
