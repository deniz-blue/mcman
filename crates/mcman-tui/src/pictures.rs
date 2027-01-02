use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use image::{imageops, imageops::FilterType, DynamicImage, ImageReader, Limits, Rgba, RgbaImage};
use mcman_output::named_colors::{Rgb, ASSUMED_TEXT};
use ratatui::layout::Size;
use ratatui_image::{
    picker::{Picker, ProtocolType},
    sliced::SlicedProtocol,
    Resize,
};

const LARGEST_DECODED: u64 = 128 * 1024 * 1024;

#[derive(Clone)]
pub struct Painter {
    picker: Arc<Picker>,
    text_color: Rgb,
    background: Rgb,
}

impl Painter {
    pub fn new(picker: Picker, background: Rgb) -> Self {
        Self {
            picker: Arc::new(picker),
            text_color: ASSUMED_TEXT,
            background,
        }
    }

    pub fn with_text_color(self, text_color: Rgb) -> Self {
        Self { text_color, ..self }
    }

    pub fn text_color(&self) -> Rgb {
        self.text_color
    }

    pub fn half_blocks(background: Rgb) -> Self {
        Self::new(Picker::halfblocks(), background)
    }

    pub fn background(&self) -> Rgb {
        self.background
    }

    pub fn draws_row_icons(&self) -> bool {
        self.picker.protocol_type() == ProtocolType::Kitty
    }

    pub fn paint_icon(&self, image: DynamicImage) -> Result<SlicedProtocol, String> {
        let two_cells = Size::new(2, 1);

        SlicedProtocol::new_with_resize(&self.picker, image, two_cells, Resize::Fit(None))
            .map_err(|error| error.to_string())
    }

    pub fn cell(&self) -> Size {
        let font = self.picker.font_size();

        Size::new(font.width.max(1), font.height.max(1))
    }

    pub fn paint(&self, bytes: &[u8], key: &PictureKey) -> Result<SlicedProtocol, String> {
        let mut image = decoded(bytes)?;
        if self.picker.protocol_type() == ProtocolType::Halfblocks {
            image = on_background(&image, self.background);
        }
        let room = Size::new(key.columns, key.rows);
        let filter = Some(FilterType::Lanczos3);
        let resize = match key.fill {
            Fill::Shrink => Resize::Fit(filter),
            Fill::Grow => Resize::Scale(filter),
        };
        let font = self.picker.font_size();
        let size = resize.size_for(&image, font, room);

        SlicedProtocol::new_with_resize(&self.picker, image, size, resize)
            .map_err(|error| error.to_string())
    }
}

fn decoded(bytes: &[u8]) -> Result<DynamicImage, String> {
    let mut reader = ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| error.to_string())?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(LARGEST_DECODED);
    reader.limits(limits);

    reader.decode().map_err(|error| error.to_string())
}

fn on_background(image: &DynamicImage, background: Rgb) -> DynamicImage {
    let (red, green, blue) = background;
    let pixel = Rgba([red, green, blue, 255]);
    let mut under = RgbaImage::from_pixel(image.width(), image.height(), pixel);
    imageops::overlay(&mut under, &image.to_rgba8(), 0, 0);

    under.into()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Fill {
    Shrink,
    Grow,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PictureKey {
    pub url: String,
    pub columns: u16,
    pub rows: u16,
    pub fill: Fill,
}

impl PictureKey {
    pub fn thumbnail(url: String) -> Self {
        Self {
            url,
            columns: 4,
            rows: 2,
            fill: Fill::Grow,
        }
    }

    pub fn columns_of_a_square(rows: u16, cell: Size) -> u16 {
        (rows * cell.height).div_ceil(cell.width)
    }

    pub fn square(url: String, rows: u16, cell: Size) -> Self {
        Self {
            url,
            columns: Self::columns_of_a_square(rows, cell),
            rows,
            fill: Fill::Grow,
        }
    }

    pub fn beside_a_name(url: String) -> Self {
        Self {
            url,
            columns: 2,
            rows: 1,
            fill: Fill::Grow,
        }
    }
}

pub enum Held {
    Loading,
    Ready(Box<SlicedProtocol>),
    Failed,
}

#[derive(Default)]
pub struct Pictures {
    terminal_painter: Option<Painter>,
    painter: Option<Painter>,
    held: HashMap<PictureKey, Held>,
    asked: Vec<PictureKey>,
    shown_empty: HashSet<String>,
}

impl Pictures {
    pub fn painter(&self) -> Option<&Painter> {
        self.painter.as_ref()
    }

    pub(crate) fn use_terminal_painter(&mut self, painter: Option<Painter>) {
        self.terminal_painter = painter;
    }

    pub(crate) fn row_icon_painter(&self) -> Option<Painter> {
        self.terminal_painter
            .clone()
            .filter(Painter::draws_row_icons)
    }

    pub(crate) fn show(&mut self, is_wanted: bool) {
        let painter = self.terminal_painter.clone().filter(|_| is_wanted);
        if painter.is_some() != self.are_shown() {
            self.painter = painter;
            self.forget();
        }
    }

    pub fn forget(&mut self) {
        self.held.clear();
        self.asked.clear();
    }

    pub fn are_shown(&self) -> bool {
        self.painter.is_some()
    }

    pub fn cell(&self) -> Size {
        self.painter
            .as_ref()
            .map_or(Size::new(10, 20), Painter::cell)
    }

    pub fn want(&mut self, key: &PictureKey) {
        if self.painter.is_some() && !self.held.contains_key(key) {
            self.held.insert(key.clone(), Held::Loading);
            self.asked.push(key.clone());
        }
    }

    pub fn get(&self, key: &PictureKey) -> Option<&Held> {
        self.held.get(key)
    }

    pub fn is_settled(&self, key: &PictureKey) -> bool {
        !matches!(self.held.get(key), Some(Held::Loading))
    }

    pub fn take_asked(&mut self) -> Vec<PictureKey> {
        std::mem::take(&mut self.asked)
    }

    pub fn arrived(&mut self, key: PictureKey, painted: Result<Box<SlicedProtocol>, String>) {
        let held = match painted {
            Ok(protocol) => Held::Ready(protocol),
            Err(_) => Held::Failed,
        };
        self.held.insert(key, held);
    }

    pub(crate) fn fail_the_loading(&mut self) {
        for held in self.held.values_mut() {
            if matches!(held, Held::Loading) {
                *held = Held::Failed;
            }
        }
    }

    pub fn mark_shown_empty(&mut self, url: &str) {
        self.shown_empty.insert(url.to_owned());
    }

    pub fn forget_which_were_shown_empty(&mut self) {
        self.shown_empty.clear();
    }

    pub fn was_shown_empty(&self, url: &str) -> bool {
        self.shown_empty.contains(url)
    }
}
