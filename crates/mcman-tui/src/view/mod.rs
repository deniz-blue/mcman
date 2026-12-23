use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};

use crate::{
    app::{App, Mode},
    icons::{Icon, IconSet},
};

mod add;
mod footer;
mod overlays;
mod settings;
mod tree;
mod tree_layout;
mod window;

const STATUS_ROWS: usize = 4;

pub(crate) fn bold() -> Style {
    Style::new().add_modifier(Modifier::BOLD)
}

pub fn draw(frame: &mut Frame, app: &mut App) {
    app.hits.clear();
    let width = frame.area().width;
    let status = footer::status(app).map(|line| Paragraph::new(line).wrap(Wrap { trim: false }));
    let status_height = status
        .as_ref()
        .map_or(0, |status| status.line_count(width).min(STATUS_ROWS));
    let hints = footer::rows(app, width);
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
    let line = match app.icons() {
        IconSet::Plain => "-",
        _ => "─",
    };
    frame.render_widget(
        Line::styled(line.repeat(usize::from(rule.width)), app.colors.dim),
        rule,
    );
    draw_body(frame, body, app);
    if let Some(status) = status {
        frame.render_widget(status, message);
    }
    footer::draw(frame, keys, app, hints);
}

fn draw_body(frame: &mut Frame, body: Rect, app: &mut App) {
    let covers_tree = matches!(
        app.mode,
        Mode::Details(_) | Mode::Preview(_) | Mode::Diff { .. }
    );

    if !covers_tree {
        tree_layout::draw(frame, body, app);
    }
    match app.mode {
        Mode::Add(_) => add::draw(frame, body, app),
        Mode::Details(_) => overlays::details(frame, body, app),
        Mode::Preview(_) => overlays::preview(frame, body, app),
        Mode::Diff { .. } => overlays::diff(frame, body, app),
        Mode::Help { .. } => overlays::help(frame, body, app),
        Mode::Settings { selected } => settings::draw(frame, body, app, selected),
        Mode::Side { selected, .. } => overlays::side(frame, body, app, selected),
        Mode::Tree | Mode::Filter | Mode::ConfirmQuit => {}
    }
}

fn draw_header(frame: &mut Frame, area: Rect, app: &App) {
    let header = &app.header;
    let icons = app.icons();
    let mut spans = vec![Span::styled(format!(" {}", header.name), bold())];
    let platform: Vec<&str> = header
        .minecraft
        .iter()
        .chain(header.loaders.first())
        .map(String::as_str)
        .collect();
    let between = match icons {
        IconSet::Plain => " - ",
        _ => " · ",
    };

    spans.push(Span::styled(
        format!("   {}", platform.join(between)),
        app.colors.dim,
    ));
    if !header.targets.is_empty() {
        let targets: Vec<&str> = header
            .targets
            .iter()
            .map(|target| target.name.as_str())
            .collect();
        let listed = icons.before(Icon::Target, &targets.join(", "));
        spans.push(Span::styled(format!("   {listed}"), app.colors.dim));
    }
    if app.is_unsaved() {
        let unsaved = icons.icon(Icon::Unsaved);
        spans.push(Span::styled(format!("  {unsaved}"), app.colors.accent));
    }
    frame.render_widget(Line::from(spans), area);
}
