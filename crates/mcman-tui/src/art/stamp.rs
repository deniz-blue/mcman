use std::collections::HashMap;

use ratatui::{layout::Rect, style::Style, Frame};
use ratatui_image::sliced::{SignedPosition, SlicedImage, SlicedProtocol};

use crate::{
    app::App,
    art::{raster::rasterize, Drawing},
    icons::{Icon, IconSet},
    pictures::Painter,
};

#[derive(Default)]
pub(crate) struct IconArt {
    drawn: HashMap<Drawing, Option<SlicedProtocol>>,
}

impl IconArt {
    pub(crate) fn of(&mut self, painter: &Painter, drawing: Drawing) -> Option<&SlicedProtocol> {
        self.drawn
            .entry(drawing)
            .or_insert_with(|| {
                let (width, height) = painter.cell();
                let pixels = (u32::from(width) * 2, u32::from(height));
                let image = rasterize(drawing, pixels, painter.text_color(), painter.background())?;

                painter.paint_icon(image).ok()
            })
            .as_ref()
    }
}

pub(crate) fn stamp(frame: &mut Frame, x: u16, y: u16, picture: &SlicedProtocol) {
    let cells = Rect::new(x, y, 2, 1);

    if frame.area().intersection(cells) == cells {
        stamp_within(frame, cells, picture);
    }
}

pub(crate) fn stamp_within(frame: &mut Frame, cells: Rect, picture: &SlicedProtocol) {
    if cells.is_empty() {
        return;
    }
    let first = &frame.buffer_mut()[(cells.x, cells.y)];
    let behind = Style::new().bg(first.bg).add_modifier(first.modifier);
    let at_its_start = SignedPosition::from((0, 0));
    frame.render_widget(SlicedImage::new(picture, at_its_start), cells);
    frame.buffer_mut().set_style(cells, behind);
}

pub(crate) fn overlay(frame: &mut Frame, app: &mut App) {
    let Some(painter) = app.icon_painter() else {
        return;
    };
    let drawings: HashMap<&str, Drawing> = Icon::ALL
        .iter()
        .filter_map(|icon| Some((IconSet::Images.icon(*icon), Drawing::of_icon(*icon)?)))
        .collect();
    let area = frame.area();
    let buffer = frame.buffer_mut();
    let found: Vec<(u16, u16, Drawing)> = area
        .positions()
        .filter_map(|at| {
            let drawing = drawings.get(buffer.cell(at)?.symbol())?;

            Some((at.x, at.y, *drawing))
        })
        .collect();

    for (x, y, drawing) in found {
        if let Some(picture) = app.art.of(&painter, drawing) {
            stamp(frame, x, y, picture);
        }
    }
}
