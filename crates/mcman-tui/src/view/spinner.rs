use std::time::SystemTime;

use ratatui::{buffer::Buffer, layout::Rect, style::Style, text::Span, widgets::Widget};

use crate::{app::ui::Ui, icons::IconSet};

const FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const PLAIN_FRAMES: [&str; 4] = ["-", "\\", "|", "/"];
const MILLISECONDS_A_FRAME: u128 = 80;

pub(crate) struct Spinner {
    frame: &'static str,
    style: Style,
}

impl Spinner {
    pub(crate) fn now(ui: &Ui) -> Self {
        let since = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default();
        let tick = (since.as_millis() / MILLISECONDS_A_FRAME) as usize;
        let frames: &[&str] = if ui.icons() == IconSet::Plain {
            &PLAIN_FRAMES
        } else {
            &FRAMES
        };

        Self {
            frame: frames[tick % frames.len()],
            style: ui.colors.accent,
        }
    }
}

impl Widget for Spinner {
    fn render(self, area: Rect, buf: &mut Buffer) {
        Span::styled(self.frame, self.style).render(area, buf);
    }
}
