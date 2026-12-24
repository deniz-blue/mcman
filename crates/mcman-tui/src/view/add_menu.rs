use ratatui::{
    layout::Rect,
    text::{Line, Span},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{App, MenuChoice},
    view::{popup, tinted},
};

const EDGE: usize = 1;
const GAP: usize = 3;
const LETTER: usize = 1;

struct Columns {
    icon: usize,
    name: usize,
    words: usize,
    letter: usize,
}

impl Columns {
    fn of(app: &App, choices: &[MenuChoice]) -> Self {
        let widest = |of: &dyn Fn(&MenuChoice) -> usize| choices.iter().map(of).max().unwrap_or(0);
        let icon = match app.icons().has_pictures() {
            true => widest(&|choice| app.icons().icon(choice.icon).width()) + 1,
            false => 0,
        };
        let has_letters = choices.iter().any(|choice| choice.letter.is_some());

        Self {
            icon,
            name: widest(&|choice| choice.label.width()),
            words: widest(&|choice| choice.words.width()),
            letter: if has_letters { GAP + LETTER } else { 0 },
        }
    }

    fn without_words(&self) -> usize {
        EDGE + self.icon + self.name + self.letter + EDGE
    }

    fn with_words(&self) -> usize {
        match self.words {
            0 => self.without_words(),
            words => self.without_words() + GAP + words,
        }
    }

    fn row(&self, app: &App, choice: MenuChoice, width: usize) -> Line<'static> {
        let mut spans = vec![Span::raw(" ".repeat(EDGE))];
        if self.icon > 0 {
            let icon = app.icons().icon(choice.icon);
            spans.push(Span::styled(icon, tinted(app, choice.icon)));
            spans.push(Span::raw(" ".repeat(self.icon - icon.width())));
        }
        spans.push(Span::raw(format!("{:<1$}", choice.label, self.name)));
        if width >= self.with_words() {
            spans.push(Span::raw(" ".repeat(GAP)));
            spans.push(Span::styled(choice.words, app.colors.dim));
        }
        if let Some(letter) = choice.letter {
            let used: usize = spans.iter().map(Span::width).sum();
            let before_the_letter = width.saturating_sub(used + LETTER + EDGE);
            spans.push(Span::raw(" ".repeat(before_the_letter)));
            spans.push(Span::styled(letter.to_string(), app.colors.dim));
        }

        Line::from(spans)
    }
}

pub fn place(app: &App, area: Rect, selected_row: Rect, indent: u16) -> Rect {
    let Some(menu) = app.add_menu() else {
        return Rect::default();
    };
    let columns = Columns::of(app, &menu.choices);
    let across = |columns: usize| u16::try_from(columns).unwrap_or(u16::MAX) + popup::BORDERS;
    let width = match across(columns.with_words()) <= area.width {
        true => across(columns.with_words()),
        false => across(columns.without_words()),
    };
    let count = menu.choices.len();

    popup::place(area, selected_row, indent, width, count, count)
}

pub fn draw(frame: &mut Frame, place: Rect, app: &mut App) {
    let Some(menu) = app.add_menu() else {
        return;
    };
    let columns = Columns::of(app, &menu.choices);
    let width = usize::from(place.width.saturating_sub(popup::BORDERS));
    let selected = menu.selected;
    let lines = menu
        .choices
        .iter()
        .map(|choice| columns.row(app, *choice, width))
        .collect();

    popup::draw(frame, place, app, lines, Some(selected));
}
