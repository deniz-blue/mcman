use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
    text::{Line, Span},
    widgets::Widget,
};

use crate::{
    format::{self, columns},
    style::{GRAY, GUTTER, ORANGE, WHITE},
    task::{Amount, Outcome},
};

pub fn finished_line(outcome: Outcome, text: &str, amount: Option<Amount>) -> Line<'static> {
    let mut spans = vec![
        Span::styled(
            gutter(label_of(outcome)),
            Style::new().fg(color_of(outcome)),
        ),
        Span::raw(" "),
        Span::styled(text.to_owned(), Style::new().fg(WHITE)),
    ];

    if let Some(amount) = amount {
        spans.push(Span::raw(" "));
        spans.push(Span::styled(format::amount(amount), Style::new().fg(GRAY)));
    }

    Line::from(spans)
}

pub fn target_line(label: &str, size: Amount, folder: &str) -> Line<'static> {
    let mut line = finished_line(Outcome::Built, label, Some(size));
    line.spans
        .push(Span::styled(format!("  {folder}"), Style::new().fg(GRAY)));

    line
}

pub fn draw_finished(lines: &[Line], area: Rect, buf: &mut Buffer) {
    for (row, line) in area.rows().zip(lines) {
        line.render(row, buf);
    }
}

fn gutter(text: &str) -> String {
    let pad = GUTTER.saturating_sub(columns(text)) as usize;

    format!("{:pad$}{text}", "")
}

fn label_of(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Skipped => "Skipped",
        Outcome::Resolved => "Resolved",
        Outcome::Fetched => "Fetched",
        Outcome::Extracted => "Extracted",
        Outcome::Built => "Built",
        Outcome::Downloaded => "Downloaded",
        Outcome::Removed => "Removed",
        Outcome::Kept => "Kept",
    }
}

fn color_of(outcome: Outcome) -> Color {
    match outcome {
        Outcome::Skipped => GRAY,
        _ => ORANGE,
    }
}
