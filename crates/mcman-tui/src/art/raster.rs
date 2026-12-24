use image::{
    imageops::{self, FilterType},
    DynamicImage, RgbaImage,
};
use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg::{Options, Resolvers, Tree},
};

use crate::{
    art::{Drawing, Ink},
    colors::{visible_on, Rgb},
    icons::IconSet,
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

fn inked(svg: &str, ink: Ink, text: Rgb, background: Rgb) -> String {
    let wanted = match ink {
        Ink::OwnColours => return svg.to_owned(),
        Ink::OfTheText => text,
        Ink::Of(wanted) => wanted,
    };
    let (red, green, blue) = visible_on(wanted, background, VISIBLE_PICTURE);

    painted(svg, &format!("#{red:02x}{green:02x}{blue:02x}"))
}

pub(super) fn rasterize(
    drawing: Drawing,
    set: IconSet,
    size: (u32, u32),
    text: Rgb,
    background: Rgb,
) -> Option<DynamicImage> {
    let (file, ink) = drawing.art(set);

    match image::load_from_memory(file) {
        Ok(picture) => Some(fitted(&picture, size)),
        Err(_) => {
            let svg = std::str::from_utf8(file).ok()?;

            rendered(&inked(svg, ink, text, background), size)
        }
    }
}

fn without_empty_margin(picture: &DynamicImage) -> DynamicImage {
    let (columns, rows): (Vec<u32>, Vec<u32>) = picture
        .to_rgba8()
        .enumerate_pixels()
        .filter(|(.., pixel)| pixel[3] > 0)
        .map(|(column, row, _)| (column, row))
        .unzip();
    let bounds = (
        columns.iter().min(),
        columns.iter().max(),
        rows.first(),
        rows.last(),
    );

    match bounds {
        (Some(&left), Some(&right), Some(&top), Some(&bottom)) => {
            picture.crop_imm(left, top, right - left + 1, bottom - top + 1)
        }
        _ => picture.clone(),
    }
}

fn fitted(picture: &DynamicImage, (width, height): (u32, u32)) -> DynamicImage {
    let picture = without_empty_margin(picture);
    let side = width.min(height);
    let longest = picture.width().max(picture.height());
    let scaled = match side / longest {
        0 => picture.resize(side, side, FilterType::Lanczos3),
        times => picture.resize_exact(
            picture.width() * times,
            picture.height() * times,
            FilterType::Nearest,
        ),
    };
    let mut canvas = RgbaImage::new(width, height);
    let left = (width - scaled.width()) / 2;
    let top = (height - scaled.height()) / 2;
    imageops::overlay(&mut canvas, &scaled.to_rgba8(), left.into(), top.into());

    canvas.into()
}

fn rendered(svg: &str, (width, height): (u32, u32)) -> Option<DynamicImage> {
    let tree = Tree::from_str(svg, &Options::default(), &Resolvers::default()).ok()?;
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
    fn every_drawing_rasterizes_to_something_visible_in_both_sets() {
        let of_icons = Icon::ALL.iter().filter_map(|icon| Drawing::of_icon(*icon));
        let of_files = [
            "a.jar", "a.toml", "a.json", "a.yml", "a.md", "a.js", "a.lua", "a.log",
        ]
        .map(Drawing::of_file);
        let platforms = PlatformKind::ALL
            .iter()
            .filter_map(|kind| Drawing::of_icon(Icon::of_platform(*kind)));

        for drawing in of_icons.chain(of_files).chain(platforms) {
            for set in [IconSet::Original, IconSet::Stroke] {
                let image = rasterize(drawing, set, (20, 22), (255, 255, 255), (0, 0, 0))
                    .unwrap()
                    .to_rgba8();
                let painted = image.pixels().filter(|pixel| pixel[3] > 64).count();

                assert!(painted > 30, "{drawing:?} in {set:?} painted {painted}");
            }
        }
    }

    #[test]
    fn a_picture_smaller_than_its_room_grows_by_whole_pixels() {
        let dot = |x: u32, y: u32| image::Rgba([(x * 100) as u8, (y * 100) as u8, 0, 255]);
        let small = DynamicImage::from(RgbaImage::from_fn(2, 2, dot));

        let grown = fitted(&small, (6, 8)).to_rgba8();

        for (x, y, pixel) in grown.enumerate_pixels() {
            let expected = match y {
                1..=6 => dot(x / 3, (y - 1) / 3),
                _ => image::Rgba([0; 4]),
            };
            assert_eq!(*pixel, expected, "{x},{y}");
        }
    }

    #[test]
    fn the_empty_margin_of_a_picture_takes_no_room() {
        let dot = image::Rgba([200, 0, 0, 255]);
        let framed = DynamicImage::from(RgbaImage::from_fn(12, 12, |x, y| match (x, y) {
            (5, 4..=7) => dot,
            _ => image::Rgba([0; 4]),
        }));

        let grown = fitted(&framed, (8, 8)).to_rgba8();

        let painted: Vec<(u32, u32)> = grown
            .enumerate_pixels()
            .filter(|(.., pixel)| **pixel == dot)
            .map(|(x, y, _)| (x, y))
            .collect();
        let whole_height = (0..8).flat_map(|y| [(3, y), (4, y)]).collect::<Vec<_>>();
        assert_eq!(painted, whole_height);
    }
}
