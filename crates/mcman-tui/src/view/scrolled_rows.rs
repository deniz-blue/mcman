use std::ops::Range;

use ratatui::layout::Rect;

#[derive(Clone, Copy)]
pub struct Visible {
    pub place: Rect,
    pub skipped: u16,
}

impl From<Rect> for Visible {
    fn from(place: Rect) -> Self {
        Self { place, skipped: 0 }
    }
}

pub struct ScrolledRows {
    area: Rect,
    rows: Vec<Rect>,
    scroll: u16,
}

impl ScrolledRows {
    pub fn stacked(area: Rect, heights: impl IntoIterator<Item = u16>) -> Self {
        let rows = heights.into_iter().scan(0u16, |y, height| {
            let row = Rect {
                x: 0,
                y: *y,
                width: area.width,
                height,
            };
            *y = y.saturating_add(height);

            Some(row)
        });

        Self::placed(area, rows)
    }

    pub fn placed(area: Rect, rows: impl IntoIterator<Item = Rect>) -> Self {
        Self {
            area,
            rows: rows.into_iter().collect(),
            scroll: 0,
        }
    }

    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    pub fn lines_of(&self, row: usize) -> Range<u16> {
        self.rows[row].y..self.rows[row].bottom()
    }

    pub fn showing_row(mut self, row: usize) -> Self {
        self.keep_row_in_view(row, 0);
        self
    }

    pub fn keep_row_in_view(&mut self, row: usize, kept_first: usize) -> usize {
        let row = row.min(self.rows.len().saturating_sub(1));
        let Some(end) = self.rows.get(row).map(|row| row.bottom()) else {
            return 0;
        };
        let fits = |from: &usize| end - self.rows[*from].y <= self.area.height;
        let needed = (0..row).find(fits).unwrap_or(row);
        let first = kept_first.min(row).max(needed);
        self.scroll = self.rows[first].y;

        first
    }

    pub fn whole_rows_from(&self, first: usize) -> Range<usize> {
        let rows = &self.rows[first..];
        let top = rows.first().map_or(0, |row| row.y);
        let whole = rows
            .iter()
            .take_while(|row| row.bottom() - top <= self.area.height)
            .count();

        first..first + whole.max(1)
    }

    pub fn scroll_to_row(&mut self, row: usize) -> usize {
        let last = self.rows.len().saturating_sub(1);
        let last_page =
            (0..=last).find(|first| self.whole_rows_from(*first).end == self.rows.len());
        let row = row.min(last_page.unwrap_or(last));
        self.scroll = self.rows.get(row).map_or(0, |row| row.y);

        row
    }

    fn furthest_scroll(&self) -> u16 {
        let total = self.rows.iter().map(|row| row.bottom()).max();

        total.unwrap_or(0).saturating_sub(self.area.height)
    }

    pub fn keep_lines_in_view(&mut self, lines: Range<u16>, kept_scroll: u16) -> u16 {
        self.scroll = kept_scroll
            .min(lines.start)
            .max(lines.end.saturating_sub(self.area.height))
            .min(self.furthest_scroll());

        self.scroll
    }

    pub fn scroll_further(&mut self, lines: u16) -> u16 {
        let further = lines.min(self.furthest_scroll().saturating_sub(self.scroll));
        self.scroll += further;

        further
    }

    pub fn visible_row(&self, row: usize) -> Option<Visible> {
        let row = self.rows.get(row)?;
        let skipped = self.scroll.saturating_sub(row.y);
        let down = row.y.saturating_sub(self.scroll);
        if skipped >= row.height || down >= self.area.height {
            return None;
        }
        let place = Rect {
            x: self.area.x + row.x,
            y: self.area.y + down,
            width: row.width,
            height: row.height - skipped,
        };

        Some(Visible {
            place: place.intersection(self.area),
            skipped,
        })
    }
}
