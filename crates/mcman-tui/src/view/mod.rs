use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};

use crate::{
    app::{App, Page},
    art,
    icons::{Icon, IconSet},
    pictures::{Held, PictureKey},
};

mod add_menu;
mod confirm;
mod crumbs;
mod entry_page;
mod footer;
mod list;
mod menu;
mod pages;
mod pick;
mod project;
mod results;
mod settings;
mod tab_strip;
mod target_gets;
mod thumbnail;
mod tree;
mod tree_layout;

pub(crate) use project::columns_of_the_body;
pub(crate) use tree::{contents_of, icon_and_name};

const STATUS_ROWS: usize = 4;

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
    match app.icons().icon(icon) {
        "" => vec![Span::raw(text.to_owned())],
        drawn => vec![
            Span::styled(drawn, tinted(app, icon)),
            Span::raw(format!(" {text}")),
        ],
    }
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
    let hints = footer::rows(app, width);
    let [header, under_header, body, message, keys] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(status_height as u16),
        Constraint::Length(hints.len() as u16),
    ])
    .areas(frame.area());

    app.page_rows = usize::from(body.height).saturating_sub(1).max(1);
    crumbs::draw(frame, header, app);
    rule(frame, under_header, app);
    draw_page(frame, body, app);
    if let Some(status) = status {
        frame.render_widget(status, message);
    }
    footer::draw(frame, keys, app, hints);
    art::overlay(frame, app);
}

fn draw_page(frame: &mut Frame, body: Rect, app: &mut App) {
    match app.page() {
        Page::Tree => tree_layout::draw(frame, body, app),
        Page::Details(_) => pages::details(frame, body, app),
        Page::Entry(_) => entry_page::draw(frame, body, app),
        Page::Pick(_) => pick::draw(frame, body, app),
        Page::AddMenu(_) => add_menu::draw(frame, body, app),
        Page::Gets(_) => target_gets::draw(frame, body, app),
        Page::Project(_) => project::draw(frame, body, app),
        Page::Preview(_) => pages::preview(frame, body, app),
        Page::Add(_) => results::add(frame, body, app),
        Page::Choose(_) => results::choose(frame, body, app),
        Page::Confirm(_) => confirm::draw(frame, body, app),
        Page::Destination { .. } => confirm::destinations(frame, body, app),
        Page::Side(_) => pages::side(frame, body, app),
        Page::Diff { .. } => pages::diff(frame, body, app),
        Page::Help { .. } => pages::help(frame, body, app),
        Page::Settings { .. } => settings::draw(frame, body, app),
        Page::Choice { .. } => settings::choice(frame, body, app),
    }
}
