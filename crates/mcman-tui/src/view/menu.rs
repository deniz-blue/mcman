use ratatui::{
    layout::Rect,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};

use crate::{app::App, hits::Target};

const BETWEEN_COLUMNS: u16 = 3;
const NARROWEST_LABELS: u16 = 12;
const NARROWEST_VALUES: u16 = 18;
const AROUND_THE_VALUE: u16 = 4;

pub struct MenuRow {
    pub label: Line<'static>,
    pub value: Option<Line<'static>>,
    pub opens: bool,
}

#[derive(Clone, Copy)]
pub struct MenuColumns {
    labels: u16,
    values: u16,
}

fn widest(widths: impl Iterator<Item = usize>) -> u16 {
    u16::try_from(widths.max().unwrap_or(0)).unwrap_or(u16::MAX)
}

fn wrapped(line: &Line<'static>) -> Paragraph<'static> {
    Paragraph::new(line.clone()).wrap(Wrap { trim: true })
}

impl MenuColumns {
    pub fn fitting(rows: &[MenuRow], width: u16) -> Self {
        let with_values = rows.iter().filter(|row| row.value.is_some());
        let labels = widest(with_values.map(|row| row.label.width())) + BETWEEN_COLUMNS;
        let labels = labels.max(NARROWEST_LABELS);
        let values = widest(
            rows.iter()
                .filter_map(|row| row.value.as_ref().map(Line::width)),
        );
        let alone = rows.iter().filter(|row| row.value.is_none());
        let alone = widest(alone.map(|row| row.label.width()));
        let values = values
            .max(NARROWEST_VALUES)
            .max(alone.saturating_sub(labels))
            .min(width.saturating_sub(labels + AROUND_THE_VALUE));

        Self {
            labels,
            values: values.max(1),
        }
    }

    pub fn rows_taken(self, row: &MenuRow) -> u16 {
        let lines = row
            .value
            .as_ref()
            .map(|value| wrapped(value).line_count(self.values));

        u16::try_from(lines.unwrap_or(1).max(1)).unwrap_or(u16::MAX)
    }

    pub fn value_place(self, place: Rect) -> Rect {
        Rect {
            x: place.x + 1 + self.labels,
            width: self.values,
            ..place
        }
        .intersection(place)
    }

    pub fn draw(
        self,
        frame: &mut Frame,
        place: Rect,
        app: &mut App,
        row: MenuRow,
        index: Option<usize>,
        is_selected: bool,
    ) {
        let place = Rect {
            width: place
                .width
                .min(self.labels + self.values + AROUND_THE_VALUE),
            ..place
        };
        if let Some(index) = index {
            let hovered = app.pointer.is_some_and(|pointer| place.contains(pointer));
            match (is_selected, hovered) {
                (true, _) => frame.buffer_mut().set_style(place, app.colors.selected),
                (_, true) => frame.buffer_mut().set_style(place, app.colors.hover),
                _ => {}
            }
            app.hits.add(place, Target::Item(index));
        }
        let label_width = match row.value {
            Some(_) => self.labels,
            None => self.labels + self.values,
        };
        let label_place = Rect {
            x: place.x + 1,
            width: label_width,
            height: 1,
            ..place
        };
        frame.render_widget(row.label, label_place.intersection(place));
        if let Some(value) = &row.value {
            frame.render_widget(wrapped(value), self.value_place(place));
        }
        if row.opens {
            let at = Rect::new(place.x + 2 + self.labels + self.values, place.y, 1, 1);
            let sign = Span::styled(app.icons().icon(crate::icons::Icon::Next), app.colors.dim);
            frame.render_widget(sign, at.intersection(place));
        }
    }
}
