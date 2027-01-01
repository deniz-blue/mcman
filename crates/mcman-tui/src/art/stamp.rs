use std::collections::HashMap;

use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    widgets::Widget,
    Frame,
};
use ratatui_image::sliced::{SignedPosition, SlicedImage, SlicedProtocol};

use crate::{
    app::App,
    art::{raster::rasterize, Drawing},
    icons::{Icon, IconSet},
    pictures::Painter,
};

#[derive(Default)]
pub(crate) struct IconArt {
    drawn: HashMap<(Drawing, IconSet), Option<SlicedProtocol>>,
}

impl IconArt {
    pub(crate) fn of(
        &mut self,
        painter: &Painter,
        drawing: Drawing,
        set: IconSet,
    ) -> Option<&SlicedProtocol> {
        self.drawn
            .entry((drawing, set))
            .or_insert_with(|| {
                let (width, height) = painter.cell();
                let pixels = (u32::from(width) * 2, u32::from(height));
                let text = painter.text_color();
                let image = rasterize(drawing, set, pixels, text, painter.background())?;

                painter.paint_icon(image).ok()
            })
            .as_ref()
    }
}

pub(crate) fn stamp(frame: &mut Frame, x: u16, y: u16, picture: &SlicedProtocol) {
    let cells = Rect::new(x, y, 2, 1);

    if frame.area().intersection(cells) == cells {
        stamp_within(frame.buffer_mut(), cells, picture);
    }
}

pub(crate) fn stamp_within(buf: &mut Buffer, cells: Rect, picture: &SlicedProtocol) {
    if cells.is_empty() {
        return;
    }
    let first = &buf[(cells.x, cells.y)];
    let behind = Style::new().bg(first.bg).add_modifier(first.modifier);
    let at_its_start = SignedPosition::from((0, 0));
    SlicedImage::new(picture, at_its_start).render(cells, buf);
    // The text colour of a kitty image placeholder is the image id and its underline colour
    // the placement, so a line or reverse video there comes out in the id's colour
    let as_a_picture = behind
        .remove_modifier(Modifier::UNDERLINED | Modifier::REVERSED)
        .underline_color(Color::Reset);
    buf.set_style(cells, as_a_picture);
}

pub(crate) fn overlay(frame: &mut Frame, app: &mut App) {
    let Some(painter) = app.ui.pictures.row_icon_painter() else {
        return;
    };
    let drawings: HashMap<&str, (Drawing, IconSet)> = IconSet::ALL
        .into_iter()
        .filter(|set| set.is_drawn_as_images())
        .flat_map(|set| {
            Icon::ALL
                .iter()
                .filter_map(move |icon| Some((set.icon(*icon), (Drawing::of_icon(*icon)?, set))))
        })
        .collect();
    let area = frame.area();
    let buffer = frame.buffer_mut();
    let found: Vec<(u16, u16, Drawing, IconSet)> = area
        .positions()
        .filter_map(|at| {
            let (drawing, set) = *drawings.get(buffer.cell(at)?.symbol())?;

            Some((at.x, at.y, drawing, set))
        })
        .collect();

    for (x, y, drawing, set) in found {
        if let Some(picture) = app.ui.art.of(&painter, drawing, set) {
            stamp(frame, x, y, picture);
        }
    }
}
