use ratatui::style::{Color, Modifier, Style};

pub type Rgb = (u8, u8, u8);

const READABLE: f64 = 4.5;
const BLACK: Rgb = (0, 0, 0);
const WHITE: Rgb = (255, 255, 255);

#[derive(Clone, Copy, Debug)]
pub struct Colors {
    pub dim: Style,
    pub accent: Style,
    pub from_disk: Style,
    pub good: Style,
    pub bad: Style,
    pub selected: Style,
    pub hover: Style,
    pub button: Style,
    pub add_button: Style,
    pub remove_button: Style,
}

impl Default for Colors {
    fn default() -> Self {
        Self::of_an_unknown_terminal()
    }
}

impl Colors {
    pub fn of_an_unknown_terminal() -> Self {
        let plain = Style::new();
        let bold = plain.add_modifier(Modifier::BOLD);

        Self {
            dim: plain,
            accent: bold,
            from_disk: plain,
            good: plain,
            bad: bold,
            selected: plain.add_modifier(Modifier::REVERSED),
            hover: plain.add_modifier(Modifier::UNDERLINED),
            button: plain.add_modifier(Modifier::REVERSED),
            add_button: plain.add_modifier(Modifier::REVERSED),
            remove_button: plain.add_modifier(Modifier::REVERSED),
        }
    }

    pub fn on(foreground: Rgb, background: Rgb) -> Self {
        let dark = luminance(background) < 0.18;
        let lit = if dark { WHITE } else { BLACK };
        let selected = mix(background, foreground, 0.18);
        let hover = mix(background, foreground, 0.09);
        let see_through_over_a_wallpaper = mix(background, lit, 0.1);
        let behind = [background, see_through_over_a_wallpaper, selected, hover];
        let is_readable = |color: Rgb| {
            behind
                .iter()
                .all(|under| contrast(color, *under) >= READABLE)
        };
        let strongest = if is_readable(foreground) {
            foreground
        } else {
            lit
        };
        let readable = |wanted: Rgb| {
            (0..=20)
                .map(|step| mix(wanted, strongest, f64::from(step) / 20.0))
                .find(|color| is_readable(*color))
                .unwrap_or(strongest)
        };
        let either = |on_dark, on_light| readable(if dark { on_dark } else { on_light });
        let written = |color| Style::new().fg(rgb(color));
        let filled = |color| Style::new().bg(rgb(color)).fg(rgb(background));
        let good = either((135, 222, 150), (20, 112, 45));
        let bad = either((255, 135, 150), (176, 24, 45));

        Self {
            dim: written(readable(mix(background, foreground, 0.55))),
            accent: written(either((196, 167, 255), (104, 60, 180))),
            from_disk: written(either((125, 196, 214), (20, 96, 122))),
            good: written(good),
            bad: written(bad),
            selected: Style::new().bg(rgb(selected)),
            hover: Style::new().bg(rgb(hover)),
            button: written(strongest).bg(rgb(selected)),
            add_button: filled(good),
            remove_button: filled(bad),
        }
    }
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
