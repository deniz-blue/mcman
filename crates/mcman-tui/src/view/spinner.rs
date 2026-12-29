use ratatui::{buffer::Buffer, layout::Rect, style::Style, text::Span, widgets::Widget};

const FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

pub struct Spinner<'a> {
    frames: &'a [&'a str],
    tick: usize,
    style: Style,
}

impl<'a> Spinner<'a> {
    pub fn new(tick: usize) -> Self {
        Self {
            frames: &FRAMES,
            tick,
            style: Style::new(),
        }
    }

    pub fn frames(mut self, frames: &'a [&'a str]) -> Self {
        self.frames = frames;
        self
    }

    pub fn style(mut self, style: impl Into<Style>) -> Self {
        self.style = style.into();
        self
    }
}

impl Widget for Spinner<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        Span::styled(self.frames[self.tick % self.frames.len()], self.style).render(area, buf);
    }
}
