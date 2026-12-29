use std::io::Write;

use console::{strip_ansi_codes, Style};
use indicatif::MultiProgress;

use crate::task::{Amount, Outcome};

pub const GUTTER: usize = 12;
const WARNING_WIDTH: usize = 72;

pub const WHITE: Style = Style::new().for_stderr().true_color(0xEF, 0xE9, 0xE1);
pub const GRAY: Style = Style::new().for_stderr().true_color(0x75, 0x6D, 0x63);
pub const DARK_GRAY: Style = Style::new().for_stderr().true_color(0x4A, 0x44, 0x3D);
pub const ORANGE: Style = Style::new().for_stderr().true_color(0xD9, 0xA1, 0x4E);

#[derive(Clone)]
pub struct Screen(pub MultiProgress);

impl Screen {
    pub fn print(&self, line: &str) {
        if self.0.is_hidden() {
            let _ = writeln!(std::io::stderr(), "{}", strip_ansi_codes(line).trim_end());
        } else {
            let _ = self.0.println(line);
        }
    }

    pub fn warn(&self, text: &str) {
        for line in textwrap::wrap(&format!("warning: {text}"), WARNING_WIDTH) {
            self.print(&line);
        }
    }
}

impl Outcome {
    pub(crate) fn line(self, name: &str, amount: Option<Amount>, after: &str) -> String {
        let colour = match self {
            Self::Skipped => GRAY,
            _ => ORANGE,
        };
        let label = colour.apply_to(format!("{:>GUTTER$}", self.to_string()));
        let amount = amount
            .map(|amount| format!(" {amount}"))
            .unwrap_or_default();

        format!(
            "{label} {}{}",
            WHITE.apply_to(name),
            GRAY.apply_to(format!("{amount}{after}"))
        )
    }
}
