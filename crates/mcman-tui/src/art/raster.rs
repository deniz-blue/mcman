use image::{DynamicImage, RgbaImage};
use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg::{Options, Resolvers, Tree},
};

use crate::{
    art::{Drawing, Ink},
    colors::{visible_on, Rgb},
};

const VISIBLE_PICTURE: f64 = 3.0;

fn written_colours(svg: &str) -> impl Iterator<Item = (usize, usize)> + '_ {
    svg.match_indices('#').filter_map(|(at, _)| {
        let digits = svg[at + 1..]
            .chars()
            .take_while(char::is_ascii_hexdigit)
            .count();
        let is_a_value = svg[..at].ends_with(['"', ':']);

        (is_a_value && matches!(digits, 3 | 6)).then_some((at, at + 1 + digits))
    })
}

fn painted(svg: &str, ink: &str) -> String {
    let mut painted = String::with_capacity(svg.len());
    let mut copied = 0;
    for (start, end) in written_colours(svg) {
        painted.push_str(&svg[copied..start]);
        painted.push_str(ink);
        copied = end;
    }
    painted.push_str(&svg[copied..]);

    if copied > 0 || svg.contains("currentColor") {
        painted.replace("currentColor", ink)
    } else {
        painted.replacen("<svg ", &format!("<svg fill=\"{ink}\" "), 1)
    }
}

fn inked(drawing: Drawing, text: Rgb, background: Rgb) -> String {
    let wanted = match drawing.ink() {
        Ink::OwnColours => return drawing.svg().to_owned(),
        Ink::OfTheText => text,
        Ink::Of(wanted) => wanted,
    };
    let (red, green, blue) = visible_on(wanted, background, VISIBLE_PICTURE);

    painted(drawing.svg(), &format!("#{red:02x}{green:02x}{blue:02x}"))
}

pub(super) fn rasterize(
    drawing: Drawing,
    (width, height): (u32, u32),
    text: Rgb,
    background: Rgb,
) -> Option<DynamicImage> {
    let svg = inked(drawing, text, background);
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
    use mcman_model::platform::PlatformKind;

    use super::*;
    use crate::icons::Icon;

    #[test]
    fn every_drawing_rasterizes_to_something_visible() {
        let of_icons = Icon::ALL.iter().filter_map(|icon| Drawing::of_icon(*icon));
        let of_files = [
            "a.jar", "a.toml", "a.json", "a.yml", "a.md", "a.js", "a.lua", "a.log",
        ]
        .map(Drawing::of_file);
        let platforms = PlatformKind::ALL
            .iter()
            .filter_map(|kind| Drawing::of_icon(Icon::of_platform(*kind)));

        for drawing in of_icons.chain(of_files).chain(platforms) {
            let image = rasterize(drawing, (20, 22), (255, 255, 255), (0, 0, 0))
                .unwrap()
                .to_rgba8();
            let painted = image.pixels().filter(|pixel| pixel[3] > 128).count();

            assert!(painted > 30, "{drawing:?} painted {painted}");
        }
    }
}
