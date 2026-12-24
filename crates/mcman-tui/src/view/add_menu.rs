use ratatui::{
    layout::Rect,
    text::{Line, Span},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{App, MenuChoice},
    icons::Icon,
    view::{popup, tinted},
};

const EDGE: usize = 1;
const GAP: usize = 3;
const LETTER: usize = 1;

struct Columns {
    icon: usize,
    logo: usize,
    name: usize,
    words: usize,
    letter: usize,
}

impl Columns {
    fn of(app: &App, choices: &[MenuChoice]) -> Self {
        let widest = |of: &dyn Fn(&MenuChoice) -> usize| choices.iter().map(of).max().unwrap_or(0);
        let column_of = |icon_in: &dyn Fn(&MenuChoice) -> Option<Icon>| {
            let width =
                widest(&|choice| icon_in(choice).map_or(0, |icon| app.icons().icon(icon).width()));
            match app.icons().has_pictures() && width > 0 {
                true => width + 1,
                false => 0,
            }
        };
        let has_letters = choices.iter().any(|choice| choice.letter.is_some());

        Self {
            icon: column_of(&|choice| Some(choice.icon)),
            logo: column_of(&|choice| choice.logo),
            name: widest(&|choice| choice.label.width()),
            words: widest(&|choice| choice.words.width()),
            letter: if has_letters { GAP + LETTER } else { 0 },
        }
    }

    fn without_words(&self) -> usize {
        EDGE + self.icon + self.logo + self.name + self.letter + EDGE
    }

    fn with_words(&self) -> usize {
        match self.words {
            0 => self.without_words(),
            words => self.without_words() + GAP + words,
        }
    }

    fn row(&self, app: &App, choice: MenuChoice, width: usize) -> Line<'static> {
        let mut spans = vec![Span::raw(" ".repeat(EDGE))];
        for (column, icon) in [(self.icon, Some(choice.icon)), (self.logo, choice.logo)] {
            if column == 0 {
                continue;
            }
            let drawn = icon.map_or("", |icon| app.icons().icon(icon));
            if let Some(icon) = icon {
                spans.push(Span::styled(drawn, tinted(app, icon)));
            }
            spans.push(Span::raw(" ".repeat(column - drawn.width())));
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
