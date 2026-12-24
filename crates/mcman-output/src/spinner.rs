use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::Widget,
};

const FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

pub struct Spinner<'a> {
    frames: &'a [&'a str],
    tick: usize,
    label: Option<Line<'a>>,
    style: Style,
}

impl<'a> Spinner<'a> {
    pub fn new(tick: usize) -> Self {
        Self {
            frames: &FRAMES,
            tick,
            label: None,
            style: Style::new(),
        }
    }

    pub fn frames(mut self, frames: &'a [&'a str]) -> Self {
        self.frames = frames;
        self
    }

    pub fn label(mut self, label: impl Into<Line<'a>>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn style(mut self, style: impl Into<Style>) -> Self {
        self.style = style.into();
        self
    }
}

impl Widget for Spinner<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let frame = Span::styled(self.frames[self.tick % self.frames.len()], self.style);

        let line = match self.label {
            Some(label) => {
                let mut spans = vec![frame, Span::raw(" ")];
                spans.extend(label.spans);
                Line::from(spans)
            }
            None => Line::from(frame),
        };

        line.render(area, buf);
    }
}
