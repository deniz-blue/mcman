use std::time::{Duration, Instant};

use crate::{
    app::{bases_of, App},
    markdown,
    pictures::{Fill, PictureKey},
    view::columns_of_the_body,
};

const LONGEST_WAIT_FOR_PICTURES: Duration = Duration::from_millis(1500);
const PICTURE_ROWS: u16 = 20;
pub(crate) const ROWS_KEPT_FOR_A_LATE_PICTURE: u16 = 8;

impl App {
    pub(crate) fn body_picture_key(&self, url: &str, width: Option<u32>) -> PictureKey {
        let columns_of_the_page = match self.has_panel() {
            true => self.panel_columns(),
            false => self.frame_columns,
        };
        let column = columns_of_the_body(columns_of_the_page);
        let columns = width.map_or(column, |width| {
            let cell = u32::from(self.pictures.cell().0);

            u16::try_from(width.div_ceil(cell))
                .unwrap_or(column)
                .min(column)
        });
        let rows = match self.pictures.was_shown_empty(url) {
            true => ROWS_KEPT_FOR_A_LATE_PICTURE,
            false => PICTURE_ROWS,
        };

        PictureKey {
            url: url.to_owned(),
            columns: columns.max(1),
            rows,
            fill: Fill::Shrink,
        }
    }

    pub(crate) fn show_body_when_ready(&mut self, now: Instant) {
        let Some(view) = self.project() else {
            return;
        };
        let Some(page) = view.loaded().filter(|_| !view.is_body_shown) else {
            return;
        };
        let wanted: Vec<PictureKey> = match self.pictures.are_shown() {
            true => markdown::pictures_in(&page.body, &bases_of(page))
                .into_iter()
                .map(|picture| self.body_picture_key(&picture.url, picture.width))
                .collect(),
            false => Vec::new(),
        };
        let since = view.waiting_since.unwrap_or(now);
        for key in &wanted {
            self.pictures.want(key);
        }
        let is_ready = wanted.iter().all(|key| self.pictures.is_settled(key))
            || now.duration_since(since) >= LONGEST_WAIT_FOR_PICTURES;

        if let Some(view) = self.project_mut() {
            view.waiting_since = Some(since);
            view.is_body_shown = is_ready;
        }
    }
}
