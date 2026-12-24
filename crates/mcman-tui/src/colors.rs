use ratatui::style::{Color, Modifier, Style};

pub type Rgb = (u8, u8, u8);

const READABLE: f64 = 4.5;
const BLACK: Rgb = (0, 0, 0);
const WHITE: Rgb = (255, 255, 255);

pub const TARGET: Rgb = (230, 196, 90);
pub const INCLUDE: Rgb = (161, 180, 248);
pub const GROUP: Rgb = (213, 156, 200);
pub const ADDON: Rgb = (137, 205, 195);
pub const PLATFORM: Rgb = (143, 208, 138);
pub const FILES: Rgb = (139, 154, 171);

#[derive(Clone, Copy, Debug)]
pub struct Colors {
    pub dim: Style,
    pub accent: Style,
    pub from_disk: Style,
    pub good: Style,
    pub bad: Style,
    pub selected: Style,
    pub hover: Style,
    pub raised: Style,
    pub field: Style,
    pub button: Style,
    pub hovered_button: Style,
    pub focused_button: Style,
    pub focused_dangerous_button: Style,
    text_on: Option<TextOn>,
}

#[derive(Clone, Copy, Debug)]
struct TextOn {
    backgrounds: [Rgb; 5],
    strongest: Rgb,
}

impl TextOn {
    fn is_readable(&self, color: Rgb) -> bool {
        self.backgrounds
            .iter()
            .all(|under| contrast(color, *under) >= READABLE)
    }

    fn readable(&self, wanted: Rgb) -> Style {
        let color = (0..=20)
            .map(|step| mix(wanted, self.strongest, f64::from(step) / 20.0))
            .find(|color| self.is_readable(*color))
            .unwrap_or(self.strongest);

        Style::new().fg(rgb(color))
    }
}

impl Default for Colors {
    fn default() -> Self {
        Self::without_colors()
    }
}

impl Colors {
    pub fn without_colors() -> Self {
        let plain = Style::new();
        let bold = plain.add_modifier(Modifier::BOLD);

        Self {
            dim: plain.add_modifier(Modifier::DIM),
            accent: bold,
            from_disk: plain,
            good: plain,
            bad: bold,
            selected: plain.add_modifier(Modifier::REVERSED),
            hover: plain.add_modifier(Modifier::UNDERLINED),
            raised: plain,
            field: plain.add_modifier(Modifier::UNDERLINED),
            button: bold,
            hovered_button: bold.add_modifier(Modifier::UNDERLINED),
            focused_button: bold.add_modifier(Modifier::REVERSED),
            focused_dangerous_button: bold.add_modifier(Modifier::REVERSED),
            text_on: None,
        }
    }

    pub fn has_fills(&self) -> bool {
        self.text_on.is_some()
    }

    pub fn without_underline_colors(mut self) -> Self {
        self.field.underline_color = None;

        self
    }

    pub fn tint(&self, wanted: Rgb) -> Style {
        self.text_on
            .map_or_else(Style::new, |text| text.readable(wanted))
    }

    pub fn on(foreground: Rgb, background: Rgb) -> Self {
        let dark = luminance(background) < 0.18;
        let lit = if dark { WHITE } else { BLACK };
        let selected = mix(background, foreground, 0.18);
        let hover = mix(background, foreground, 0.09);
        let see_through_over_a_wallpaper = mix(background, lit, 0.1);
        let button = mix(background, foreground, 0.19);
        let backgrounds = [
            background,
            see_through_over_a_wallpaper,
            selected,
            hover,
            button,
        ];
        let is_readable = |color: Rgb| {
            backgrounds
                .iter()
                .all(|under| contrast(color, *under) >= READABLE)
        };
        let text = TextOn {
            backgrounds,
            strongest: if is_readable(foreground) {
                foreground
            } else {
                lit
            },
        };
        let readable = |wanted: Rgb| text.readable(wanted);
        let either = |on_dark, on_light| readable(if dark { on_dark } else { on_light });

        let accent = either((196, 167, 255), (104, 60, 180));
        let bad = either((255, 135, 150), (176, 24, 45));
        let filled = Style::new().bg(rgb(button)).add_modifier(Modifier::BOLD);
        let focused = |fill: Style| Style {
            bg: fill.fg,
            ..Style::new()
                .fg(rgb(background))
                .add_modifier(Modifier::BOLD)
        };

        Self {
            text_on: Some(text),
            dim: readable(mix(background, foreground, 0.55)),
            accent,
            from_disk: readable(FILES),
            good: either((135, 222, 150), (20, 112, 45)),
            bad,
            selected: Style::new().bg(rgb(selected)),
            hover: Style::new().bg(rgb(hover)),
            raised: Style::new().bg(rgb(mix(background, foreground, 0.04))),
            field: Style::new()
                .add_modifier(Modifier::UNDERLINED)
                .underline_color(rgb(mix(background, foreground, 0.42))),
            button: filled,
            hovered_button: filled.add_modifier(Modifier::UNDERLINED),
            focused_button: focused(accent),
            focused_dangerous_button: focused(bad),
        }
    }
}

pub fn visible_on(wanted: Rgb, background: Rgb, at_least: f64) -> Rgb {
    let strongest = match luminance(background) < 0.18 {
        true => WHITE,
        false => BLACK,
    };

    (0..=20)
        .map(|step| mix(wanted, strongest, f64::from(step) / 20.0))
        .find(|color| contrast(*color, background) >= at_least)
        .unwrap_or(strongest)
}

fn rgb((r, g, b): Rgb) -> Color {
    Color::Rgb(r, g, b)
}

fn mix(from: Rgb, to: Rgb, share: f64) -> Rgb {
    let channel = |from: u8, to: u8| {
        (f64::from(from) + (f64::from(to) - f64::from(from)) * share).round() as u8
    };

    (
        channel(from.0, to.0),
        channel(from.1, to.1),
        channel(from.2, to.2),
    )
}

/// WCAG 2's relative luminance.
fn luminance((r, g, b): Rgb) -> f64 {
    let linear = |channel: u8| {
        let channel = f64::from(channel) / 255.0;

        match channel <= 0.04045 {
            true => channel / 12.92,
            false => ((channel + 0.055) / 1.055).powf(2.4),
        }
    };

    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (a, b) = (luminance(a), luminance(b));

    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
