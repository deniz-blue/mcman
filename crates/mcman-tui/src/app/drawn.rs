use ratatui::layout::Rect;

use crate::hits::Hits;

pub(crate) struct Drawn {
    pub hits: Hits,
    pub columns: u16,
    pub page_rows: usize,
    pub page_can_scroll: bool,
    pub sides_of_the_search: Option<(Rect, Rect)>,
    pub panel_from: Option<u16>,
}

impl Default for Drawn {
    fn default() -> Self {
        Self {
            hits: Hits::default(),
            columns: 80,
            page_rows: 10,
            page_can_scroll: false,
            sides_of_the_search: None,
            panel_from: None,
        }
    }
}

impl Drawn {
    pub(crate) fn panel_columns(&self) -> u16 {
        self.columns / 3
    }
}
