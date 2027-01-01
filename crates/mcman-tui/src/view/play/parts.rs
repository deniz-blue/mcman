use ratatui::{
    layout::Position,
    text::{Line, Text},
};
use tui_input::Input;

use crate::{
    app::{App, PlayFocus},
    hits::ClickTarget,
    view::{controls::ButtonFace, wrapped_keeping_indent, wrapped_rows},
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
            Self::Gap | Self::Prompt(_) => 1,
            Self::Buttons(buttons) => button_places(buttons, width)
                .last()
                .map_or(0, |place| place.y + 1),
            Self::Row { cells, .. } => cells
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
            Self::Row { is_selected, .. } => *is_selected,
            Self::Buttons(buttons) => buttons.iter().any(|button| button.face.is_selected),
            Self::Gap | Self::Prompt(_) => false,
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

pub(super) fn button_places(buttons: &[PlayButton], width: u16) -> Vec<Position> {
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
