use ratatui::{
    buffer::Buffer,
    layout::{Position, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Paragraph, Widget, Wrap},
    Frame,
};

use crate::{app::ui::Ui, colors::Colors, hits::ClickTarget};

pub(crate) const BUTTON_PADDING: u16 = 2;
pub(crate) const IN_A_BOX: u16 = 4;
const NARROWEST_BOX: u16 = 18;

pub(crate) struct ButtonFace {
    pub words: Line<'static>,
    pub is_dangerous: bool,
    pub is_selected: bool,
}

impl<W: Into<Line<'static>>> From<W> for ButtonFace {
    fn from(words: W) -> Self {
        Self {
            words: words.into(),
            is_dangerous: false,
            is_selected: false,
        }
    }
}

pub(crate) fn underlining(words: &str, letter: Option<char>, style: Style) -> Vec<Span<'static>> {
    let found = letter.and_then(|letter| {
        words
            .char_indices()
            .find(|(_, one)| one.eq_ignore_ascii_case(&letter))
    });
    let Some((at, one)) = found else {
        return vec![Span::styled(words.to_owned(), style)];
    };
    let end = at + one.len_utf8();
    let underlined = style.add_modifier(Modifier::UNDERLINED);

    [
        Span::styled(words[..at].to_owned(), style),
        Span::styled(words[at..end].to_owned(), underlined),
        Span::styled(words[end..].to_owned(), style),
    ]
    .into_iter()
    .filter(|span| !span.content.is_empty())
    .collect()
}

pub(crate) struct Button {
    pub face: ButtonFace,
    pub colors: Colors,
    pub pointer: Option<Position>,
}

impl ButtonFace {
    pub(crate) fn width(&self) -> u16 {
        u16::try_from(self.words.width())
            .unwrap_or(u16::MAX)
            .saturating_add(BUTTON_PADDING * 2)
    }
}

impl Button {
    pub(crate) fn place(&self, area: Rect) -> Rect {
        Rect {
            x: area.x + 1,
            width: self.face.width().min(area.width.saturating_sub(1)),
            ..area
        }
        .intersection(area)
    }
}

impl Widget for Button {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let place = self.place(area);
        let ButtonFace {
            mut words,
            is_dangerous,
            is_selected,
        } = self.face;
        let is_hovered = self.pointer.is_some_and(|pointer| place.contains(pointer));
        let style = match (is_selected, is_hovered) {
            (true, _) if is_dangerous => self.colors.focused_dangerous_button,
            (true, _) => self.colors.focused_button,
            (_, true) => self.colors.hovered_button,
            _ => self.colors.button,
        };
        if is_selected {
            for span in &mut words.spans {
                span.style.fg = None;
            }
        }
        let inside = Rect {
            x: place.x + BUTTON_PADDING,
            width: place.width.saturating_sub(BUTTON_PADDING * 2),
            ..place
        }
        .intersection(place);
        buf.set_style(place, style);
        let words = Paragraph::new(words).style(style).wrap(Wrap { trim: true });
        words.render(inside, buf);
        if !self.colors.has_fills() && !is_selected {
            bracket(buf, place);
        }
    }
}

fn bracket(buf: &mut Buffer, place: Rect) {
    let opening = (place.left(), place.top(), "[");
    let closing = (
        place.right().saturating_sub(1),
        place.bottom().saturating_sub(1),
        "]",
    );
    for (x, y, side) in [opening, closing] {
        if let Some(cell) = buf.cell_mut((x, y)) {
            cell.set_symbol(side);
        }
    }
}

pub(crate) struct BoxedValue {
    pub value: Paragraph<'static>,
    pub mark: Option<&'static str>,
    pub colors: Colors,
}

impl BoxedValue {
    pub(crate) fn width_for(widest_value: usize, room: u16) -> u16 {
        let fitting = u16::try_from(widest_value)
            .unwrap_or(u16::MAX)
            .saturating_add(IN_A_BOX);

        fitting.max(NARROWEST_BOX).min(room)
    }

    pub(crate) fn inside(area: Rect) -> Rect {
        Rect {
            x: area.x + 1,
            width: area.width.saturating_sub(IN_A_BOX),
            ..area
        }
        .intersection(area)
    }
}

impl Widget for BoxedValue {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let bottom = Rect {
            y: area.bottom().saturating_sub(1),
            height: area.height.min(1),
            ..area
        };
        buf.set_style(bottom, self.colors.field);
        self.value.render(Self::inside(area), buf);
        if let Some(mark) = self.mark {
            let at = Rect::new(area.right().saturating_sub(2), area.y, 1, 1);
            Span::styled(mark, self.colors.dim).render(at.intersection(area), buf);
        }
    }
}

impl ButtonFace {
    pub(crate) fn draw(
        self,
        ui: &mut Ui,
        frame: &mut Frame,
        area: Rect,
        target: Option<ClickTarget>,
    ) -> u16 {
        let button = Button {
            face: self,
            colors: ui.colors,
            pointer: ui.mouse.at,
        };
        let place = button.place(area);
        frame.render_widget(button, area);
        if let Some(target) = target {
            ui.drawn.hits.add(place, target);
        }

        place.width
    }
}
