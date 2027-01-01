use std::time::{Duration, Instant};

use crate::{
    app::App,
    markdown::{self, Bases},
    pictures::{Fill, PictureKey},
    view::project::columns_of_the_body,
};

const LONGEST_WAIT_FOR_PICTURES: Duration = Duration::from_millis(1500);
const PICTURE_ROWS: u16 = 20;
pub(crate) const ROWS_KEPT_FOR_A_LATE_PICTURE: u16 = 8;

impl App {
    pub(crate) fn body_picture_key(&self, url: &str, width: Option<u32>) -> PictureKey {
        let column = columns_of_the_body(self.columns_of_the_page());
        let columns = width.map_or(column, |width| {
            let cell = u32::from(self.ui.pictures.cell().width);

            u16::try_from(width.div_ceil(cell))
                .unwrap_or(column)
                .min(column)
        });
        let rows = if self.ui.pictures.was_shown_empty(url) {
            ROWS_KEPT_FOR_A_LATE_PICTURE
        } else {
            PICTURE_ROWS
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
        let is_hidden = view.is_body_shown || self.is_picking_a_version_in_the_panel(view);
        let Some(page) = view.loaded().filter(|_| !is_hidden) else {
            return;
        };
        let wanted: Vec<PictureKey> = if self.ui.pictures.are_shown() {
            markdown::pictures_in(&page.body, &Bases::of(page))
                .into_iter()
                .map(|picture| self.body_picture_key(&picture.url, picture.width))
                .collect()
        } else {
            Vec::new()
        };
        let since = view.waiting_since.unwrap_or(now);
        for key in &wanted {
            self.ui.pictures.want(key);
        }
        let is_ready = wanted.iter().all(|key| self.ui.pictures.is_settled(key))
            || now.duration_since(since) >= LONGEST_WAIT_FOR_PICTURES;

        if let Some(view) = self.project_mut() {
            view.waiting_since = Some(since);
            view.is_body_shown = is_ready;
        }
    }
}
