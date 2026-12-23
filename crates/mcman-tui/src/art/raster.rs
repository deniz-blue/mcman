use image::{DynamicImage, RgbaImage};
use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg::{Options, Resolvers, Tree},
};

use crate::{
    art::{Drawing, Ink},
    colors::Rgb,
};

fn foreground_on((red, green, blue): Rgb) -> &'static str {
    let luminance = 299 * u32::from(red) + 587 * u32::from(green) + 114 * u32::from(blue);

    match luminance < 128_000 {
        true => "#e6e6e6",
        false => "#181717",
    }
}

fn inked(drawing: Drawing, background: Rgb) -> String {
    let ink = match drawing.ink() {
        Ink::OwnColours => return drawing.svg().to_owned(),
        Ink::Of(ink) => ink,
        Ink::Foreground => foreground_on(background),
    };

    drawing
        .svg()
        .replacen("<svg ", &format!("<svg fill=\"{ink}\" "), 1)
}

pub(super) fn rasterize(
    drawing: Drawing,
    (width, height): (u32, u32),
    background: Rgb,
) -> Option<DynamicImage> {
    let svg = inked(drawing, background);
    let tree = Tree::from_str(&svg, &Options::default(), &Resolvers::default()).ok()?;
    let mut pixmap = Pixmap::new(width, height)?;
    let size = tree.size();
    let scale = width.min(height) as f32 / size.width().max(size.height());
    let left = (width as f32 - size.width() * scale) / 2.0;
    let top = (height as f32 - size.height() * scale) / 2.0;
    let placed = Transform::from_scale(scale, scale).post_translate(left, top);
    resvg::render(&tree, placed, &mut pixmap.as_mut());
    let pixels = pixmap
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let colour = pixel.demultiply();

            [colour.red(), colour.green(), colour.blue(), colour.alpha()]
        })
        .collect();

    RgbaImage::from_raw(width, height, pixels).map(DynamicImage::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icons::Icon;

    #[test]
    fn every_drawing_rasterizes_to_something_visible() {
        let of_icons = Icon::ALL.iter().filter_map(|icon| Drawing::of_icon(*icon));
        let of_files = [
            "a.jar", "a.toml", "a.json", "a.yml", "a.md", "a.js", "a.lua", "a.log",
        ]
        .map(Drawing::of_file);

        for drawing in of_icons.chain(of_files) {
            let image = rasterize(drawing, (20, 22), (0, 0, 0)).unwrap().to_rgba8();
            let painted = image.pixels().filter(|pixel| pixel[3] > 128).count();

            assert!(painted > 30, "{drawing:?} painted {painted}");
        }
    }
}
