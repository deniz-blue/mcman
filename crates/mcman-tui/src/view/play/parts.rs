use ratatui::{
    layout::{Position, Rect},
    style::Style,
    text::{Line, Span, Text},
    Frame,
};
use tui_input::Input;
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{App, PlayFocus},
    hits::ClickTarget,
    icons::Icon,
    view::{
        column::Visible, controls::ButtonFace, spinner::Spinner, text_field,
        wrapped_keeping_indent, wrapped_rows,
    },
};

pub(super) const SECOND_COLUMN: u16 = 26;

pub(super) enum Drawn {
    Words(Text<'static>),
    Spinner,
}

pub(super) struct Cell {
    pub(super) x: u16,
    pub(super) width: u16,
    pub(super) drawn: Drawn,
    pub(super) target: Option<ClickTarget>,
}

pub(super) struct PlayButton {
    pub(super) face: ButtonFace,
    pub(super) focus: PlayFocus,
}

pub(super) enum Part {
    Gap,
    Row {
        cells: Vec<Cell>,
        target: Option<ClickTarget>,
        is_selected: bool,
    },
    Buttons(Vec<PlayButton>),
    Prompt(Input),
}

impl Cell {
    pub(super) fn words(x: u16, width: u16, words: impl Into<Text<'static>>) -> Self {
        Self {
            x,
            width,
            drawn: Drawn::Words(words.into()),
            target: None,
        }
    }

    pub(super) fn spinner(x: u16) -> Self {
        Self {
            x,
            width: 1,
            drawn: Drawn::Spinner,
            target: None,
        }
    }
}

impl Part {
    pub(super) fn line(width: u16, line: Line<'static>) -> Self {
        Self::Row {
            cells: vec![Cell::words(0, width, line)],
            target: None,
            is_selected: false,
        }
    }

    pub(super) fn waiting() -> Self {
        Self::Row {
            cells: vec![Cell::spinner(0)],
            target: None,
            is_selected: false,
        }
    }

    pub(super) fn height(&self, width: u16) -> u16 {
        match self {
            Part::Gap | Part::Prompt(_) => 1,
            Part::Buttons(buttons) => button_places(buttons, width)
                .last()
                .map_or(0, |place| place.y + 1),
            Part::Row { cells, .. } => cells
                .iter()
                .map(|cell| match &cell.drawn {
                    Drawn::Words(text) => {
                        let words = wrapped_keeping_indent(text.clone());

                        wrapped_rows(&words, cell.width.max(1)).max(1)
                    }
                    Drawn::Spinner => 1,
                })
                .max()
                .unwrap_or(1),
        }
    }

    pub(super) fn holds_the_selection(&self) -> bool {
        match self {
            Part::Row { is_selected, .. } => *is_selected,
            Part::Buttons(buttons) => buttons.iter().any(|button| button.face.is_selected),
            Part::Gap | Part::Prompt(_) => false,
        }
    }
}

pub(super) fn problem_rows(app: &App, width: u16, problem: &str) -> Vec<Part> {
    problem
        .lines()
        .map(|line| Part::line(width, Line::styled(line.to_owned(), app.ui.colors.bad)))
        .collect()
}

pub(super) fn second_column(
    widest_left: usize,
    widest_right: usize,
    width: u16,
    preferred: u16,
) -> u16 {
    let after_left = u16::try_from(widest_left).unwrap_or(u16::MAX);
    let before_right = width.saturating_sub(u16::try_from(widest_right).unwrap_or(u16::MAX));

    after_left
        .saturating_add(2)
        .max(preferred)
        .min(before_right)
        .max(width / 2)
}

fn button_places(buttons: &[PlayButton], width: u16) -> Vec<Position> {
    let (mut x, mut y) = (0, 0);

    buttons
        .iter()
        .map(|button| {
            let wide = button.face.width();
            if x > 0 && x + wide > width {
                (x, y) = (0, y + 2);
            }
            let place = Position::new(x, y);
            x += wide + 2;

            place
        })
        .collect()
}

fn draw_prompt(frame: &mut Frame, place: Rect, app: &App, input: &Input) {
    let prompt = format!("{} ", app.ui.icons().icon(Icon::Prompt));
    let before = prompt.width() as u16;
    let typed = Rect {
        x: place.x + before,
        width: place.width.saturating_sub(before),
        ..place
    }
    .intersection(place);
    frame.render_widget(Line::styled(prompt, app.ui.colors.accent), place);
    let cursor = text_field(frame, typed, input, Span::default(), Style::new());
    frame.set_cursor_position(cursor);
}

fn inside_the_margins(place: Rect) -> Rect {
    Rect {
        x: place.x + 1,
        width: place.width.saturating_sub(2),
        ..place
    }
}

fn draw_buttons(
    frame: &mut Frame,
    area: Rect,
    app: &mut App,
    buttons: Vec<PlayButton>,
    visible: Visible,
) {
    let Visible { place, skipped } = visible;
    let places = button_places(&buttons, inside_the_margins(place).width);
    for (one, within) in buttons.into_iter().zip(places) {
        let Some(y) = within.y.checked_sub(skipped) else {
            continue;
        };
        let at = Rect {
            x: place.x + within.x,
            y: place.y + y,
            width: place.width.saturating_sub(within.x),
            height: 1,
        }
        .intersection(area);
        if at.is_empty() {
            continue;
        }
        let target = Some(ClickTarget::Play(one.focus));
        one.face.draw(&mut app.ui, frame, at, target);
    }
}

fn draw_cells(frame: &mut Frame, app: &mut App, cells: Vec<Cell>, visible: Visible) {
    let Visible { place, skipped } = visible;
    let inside = inside_the_margins(place);
    for cell in cells {
        let at = Rect {
            x: inside.x + cell.x,
            width: cell.width,
            ..place
        }
        .intersection(inside);
        if at.is_empty() {
            continue;
        }
        match cell.drawn {
            Drawn::Words(text) => {
                frame.render_widget(wrapped_keeping_indent(text).scroll((skipped, 0)), at);
            }
            Drawn::Spinner => {
                frame.render_widget(Spinner::now(&app.ui), Rect { height: 1, ..at });
            }
        }
        if let Some(target) = cell.target {
            app.ui.drawn.hits.add(Rect { height: 1, ..at }, target);
        }
    }
}

pub(super) fn draw_part(
    frame: &mut Frame,
    area: Rect,
    app: &mut App,
    part: Part,
    visible: Visible,
) {
    let place = visible.place;
    match part {
        Part::Gap => {}
        Part::Prompt(input) => draw_prompt(frame, inside_the_margins(place), app, &input),
        Part::Buttons(buttons) => draw_buttons(frame, area, app, buttons, visible),
        Part::Row {
            cells,
            target,
            is_selected,
        } => {
            let highlight = app.ui.highlight_of(place, is_selected);
            if let Some(highlight) = highlight.filter(|_| is_selected || target.is_some()) {
                frame.buffer_mut().set_style(place, highlight);
            }
            if let Some(target) = target {
                app.ui.drawn.hits.add(place, target);
            }
            draw_cells(frame, app, cells, visible);
        }
    }
}
