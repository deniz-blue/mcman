use ratatui::{
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};

use crate::{app::App, hits::Target, icons::Icon};

pub(crate) const BUTTON_PADDING: u16 = 2;
pub(crate) const IN_A_BOX: u16 = 4;
const NARROWEST_BOX: u16 = 18;

pub(crate) struct ButtonFace {
    pub words: Line<'static>,
    pub is_dangerous: bool,
}

impl<W: Into<Line<'static>>> From<W> for ButtonFace {
    fn from(words: W) -> Self {
        Self {
            words: words.into(),
            is_dangerous: false,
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

pub(crate) fn button(
    frame: &mut Frame,
    app: &mut App,
    area: Rect,
    face: impl Into<ButtonFace>,
    is_selected: bool,
    target: Option<Target>,
) -> u16 {
    let ButtonFace {
        mut words,
        is_dangerous,
    } = face.into();
    let width = words.width() as u16 + BUTTON_PADDING * 2;
    let width = width.min(area.width.saturating_sub(1));
    let place = Rect {
        x: area.x + 1,
        width,
        ..area
    }
    .intersection(area);
    let is_hovered = app.pointer.is_some_and(|pointer| place.contains(pointer));
    let style = match (is_selected, is_hovered) {
        (true, _) if is_dangerous => app.colors.focused_dangerous_button,
        (true, _) => app.colors.focused_button,
        (_, true) => app.colors.hovered_button,
        _ => app.colors.button,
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
    frame.buffer_mut().set_style(place, style);
    let words = Paragraph::new(words).style(style).wrap(Wrap { trim: true });
    frame.render_widget(words, inside);
    if !app.colors.has_fills() && !is_selected {
        bracket(frame, place);
    }
    if let Some(target) = target {
        app.hits.add(place, target);
    }

    width
}

fn bracket(frame: &mut Frame, place: Rect) {
    let opening = (place.left(), place.top(), "[");
    let closing = (
        place.right().saturating_sub(1),
        place.bottom().saturating_sub(1),
        "]",
    );
    for (x, y, side) in [opening, closing] {
        if let Some(cell) = frame.buffer_mut().cell_mut((x, y)) {
            cell.set_symbol(side);
        }
    }
}

pub(crate) fn field_width(widest_value: usize, room: u16) -> u16 {
    let fitting = u16::try_from(widest_value)
        .unwrap_or(u16::MAX)
        .saturating_add(IN_A_BOX);

    fitting.max(NARROWEST_BOX).min(room)
}

pub(crate) fn inside_a_field(boxed: Rect) -> Rect {
    Rect {
        x: boxed.x + 1,
        width: boxed.width.saturating_sub(IN_A_BOX),
        ..boxed
    }
    .intersection(boxed)
}

pub(crate) fn field(
    frame: &mut Frame,
    app: &App,
    boxed: Rect,
    value: Paragraph<'static>,
    mark: Option<Icon>,
    marked: Option<Style>,
) {
    if let Some(style) = marked {
        frame.buffer_mut().set_style(boxed, style);
    }
    let bottom = Rect {
        y: boxed.bottom().saturating_sub(1),
        height: boxed.height.min(1),
        ..boxed
    };
    frame.buffer_mut().set_style(bottom, app.colors.field);
    frame.render_widget(value, inside_a_field(boxed));
    if let Some(mark) = mark {
        let mark = Span::styled(app.icons().icon(mark), app.colors.dim);
        let at = Rect::new(boxed.right().saturating_sub(2), boxed.y, 1, 1);
        frame.render_widget(mark, at.intersection(boxed));
    }
}
