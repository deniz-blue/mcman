use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Clear, Paragraph, Wrap},
    Frame,
};

use crate::app::{App, Mode};

mod footer;
mod overlays;
mod search;
mod tree;

pub const ACCENT: Color = Color::Magenta;
const STATUS_ROWS: usize = 4;

pub fn dim() -> Style {
    Style::new().fg(Color::DarkGray)
}

pub fn bold() -> Style {
    Style::new().add_modifier(Modifier::BOLD)
}

pub fn selected() -> Style {
    Style::new().add_modifier(Modifier::REVERSED)
}

pub fn draw(frame: &mut Frame, app: &mut App) {
    let width = frame.area().width;
    let status = footer::status(app).map(|line| Paragraph::new(line).wrap(Wrap { trim: false }));
    let status_height = status
        .as_ref()
        .map_or(0, |status| status.line_count(width).min(STATUS_ROWS));
    let hints = footer::key_hints(app, width);
    let [header, rule, body, message, keys] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(status_height as u16),
        Constraint::Length(hints.len() as u16),
    ])
    .areas(frame.area());

    app.page = usize::from(body.height).saturating_sub(1).max(1);
    draw_header(frame, header, app);
    frame.render_widget(
        Line::styled("─".repeat(usize::from(rule.width)), dim()),
        rule,
    );

    match app.mode {
        Mode::Search(_) => search::draw(frame, body, app),
        Mode::Details(_) => overlays::details(frame, body, app),
        Mode::Diff { .. } => overlays::diff(frame, body, app),
        Mode::Help => overlays::help(frame, body, app),
        _ => tree::draw(frame, body, app),
    }
    if let Some(status) = status {
        frame.render_widget(status, message);
    }
    frame.render_widget(Paragraph::new(hints), keys);

    if let Mode::Side { selected, .. } = app.mode {
        overlays::side(frame, body, app, selected);
    }
}

fn draw_header(frame: &mut Frame, area: Rect, app: &App) {
    let header = &app.header;
    let mut spans = vec![Span::styled(format!(" {}", header.name), bold())];
    let platform: Vec<&str> = header
        .minecraft
        .iter()
        .chain(header.loaders.first())
        .map(String::as_str)
        .collect();

    spans.push(Span::styled(format!("   {}", platform.join(" · ")), dim()));
    if app.is_unsaved() {
        spans.push(Span::styled("  ●", Style::new().fg(ACCENT)));
    }
    frame.render_widget(Line::from(spans), area);
}

pub fn popup(frame: &mut Frame, area: Rect, width: u16, height: u16, title: &str) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    let inner = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    let block = Block::bordered().title(format!(" {title} "));
    let content = block.inner(inner);

    frame.render_widget(Clear, inner);
    frame.render_widget(block, inner);

    content
}
