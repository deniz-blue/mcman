use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
    text::Span,
    widgets::{StatefulWidget, Widget},
};
use unicode_width::UnicodeWidthStr;

use crate::{app::ui::Ui, hits::ClickTarget};

const GAP: u16 = 3;
const LEFT: u16 = 1;

pub(crate) struct TabStrip {
    pub tabs: Vec<(String, ClickTarget)>,
    pub chosen: usize,
    pub is_focused: bool,
}

impl TabStrip {
    fn places(&self, width: u16) -> Vec<Rect> {
        let (mut x, mut y) = (LEFT, 0);

        self.tabs
            .iter()
            .map(|(label, _)| {
                let columns = label.width() as u16;
                if x > LEFT && x + columns + LEFT > width {
                    (x, y) = (LEFT, y + 1);
                }
                let place = Rect::new(x, y, columns, 1);
                x += columns + GAP;

                place
            })
            .collect()
    }

    pub fn rows(&self, width: u16) -> u16 {
        self.places(width).last().map_or(0, |place| place.y + 1)
    }
}

impl StatefulWidget for TabStrip {
    type State = Ui;

    fn render(self, area: Rect, buf: &mut Buffer, ui: &mut Ui) {
        if self.is_focused {
            let band = Rect {
                height: self.rows(area.width),
                ..area
            };
            buf.set_style(band.intersection(area), ui.colors.selected);
        }
        let places = self.places(area.width);
        for (index, ((label, target), place)) in self.tabs.into_iter().zip(places).enumerate() {
            let place = Rect {
                x: area.x + place.x,
                y: area.y + place.y,
                ..place
            }
            .intersection(area);
            let hovered = ui.mouse.at.is_some_and(|pointer| place.contains(pointer));
            let style = match (index == self.chosen, hovered) {
                (true, _) => Style::new().add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
                (false, true) => Style::new(),
                (false, false) => ui.colors.dim,
            };
            ui.drawn.hits.add(place, target);
            Span::styled(label, style).render(place, buf);
        }
    }
}
