use std::collections::VecDeque;
use std::fmt::Write;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use console::{truncate_str, Term};
use indicatif::{ProgressBar, ProgressStyle};

use crate::{
    format::{byte_fraction, bytes},
    screen::{DelayedBar, Screen, DARK_GRAY, GRAY, GUTTER, ORANGE, WHITE},
    task::{Amount, Outcome},
};

const NAME_COLUMN: usize = 34;
const MAX_WIDTH: usize = 100;
const OUTPUT_SHOW: usize = 4;

const SPINNER: &str = "{spinner:.#d9a14e}";
const GAUGE: &str = "{bar:28.#d9a14e.on_#4a443d/#4a443d.on_#4a443d}";
const COUNT: &str = "{bar:28.#d9a14e.on_#4a443d/#4a443d.on_#4a443d} {pos}/{len}";

#[derive(Default)]
pub struct RowText {
    pub name: String,
    pub note: Option<String>,
    bytes: String,
    output: VecDeque<String>,
}

pub struct ProgressRow {
    pub screen: Screen,
    bar: ProgressBar,
    delayed: Arc<DelayedBar>,
    depth: usize,
    shown: Mutex<RowText>,
}

impl ProgressRow {
    pub fn open(screen: &Screen, parent: Option<&ProgressRow>, name: String) -> Self {
        let depth = parent.map_or(1, |parent| parent.depth + 1);
        let shown = RowText {
            name,
            ..RowText::default()
        };
        let bar = ProgressBar::hidden();
        let delayed = DelayedBar::new(bar.clone(), parent.map(|parent| parent.delayed.clone()));
        let row = Self {
            screen: screen.clone(),
            bar,
            delayed: delayed.clone(),
            depth,
            shown: Mutex::new(shown),
        };
        row.bar.set_style(row.style(SPINNER));
        row.change(|_| {});
        screen.add_later(delayed);

        row
    }

    pub fn child(&self, name: String) -> Self {
        if self.bar.length().is_none() {
            self.bar.set_style(self.style(COUNT));
        }
        self.bar
            .update(|state| state.set_len(state.len().map_or(1, |len| len + 1)));

        Self::open(&self.screen, Some(self), name)
    }

    pub fn change(&self, change: impl FnOnce(&mut RowText)) {
        let mut shown = self.shown();
        change(&mut shown);
        self.bar.set_prefix(self.title(&shown));
        self.bar.set_message(self.message(&shown));
    }

    pub fn set_progress(&self, done: u64, total: Option<u64>) {
        if let Some(total) = total {
            if self.bar.length().is_none() {
                self.bar.set_style(self.style(GAUGE));
            }
            self.bar.set_length(total);
            self.bar.set_position(done);
        }

        self.change(|shown| {
            shown.bytes = match total {
                Some(total) => byte_fraction(done, total),
                None => bytes(done),
            };
        });
    }

    pub fn append_output(&self, text: &str) {
        let line = text.replace(char::is_control, " ");

        self.change(|shown| {
            shown.output.push_back(line);
            if shown.output.len() > OUTPUT_SHOW {
                shown.output.pop_front();
            }
        });
    }

    pub fn print_finished(&self, outcome: Outcome, amount: Option<Amount>) {
        let shown = self.shown();
        let note = shown.note.as_ref().map(|note| format!(" {note}"));

        self.screen
            .print(&outcome.line(&shown.name, amount, &note.unwrap_or_default()));
    }

    fn shown(&self) -> MutexGuard<'_, RowText> {
        self.shown.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn style(&self, indicator: &str) -> ProgressStyle {
        let template = if self.depth == 1 {
            format!("{{prefix}} {indicator}{{msg}} {{elapsed:.#756d63}}")
        } else {
            format!("{{prefix:{NAME_COLUMN}!}} {indicator}{{msg}}")
        };

        ProgressStyle::with_template(&template)
            .expect("a valid template")
            .tick_chars("⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏ ")
            .progress_chars("█▉▊▋▌▍▎▏ ")
    }

    fn indent(&self) -> usize {
        2 + self.depth.saturating_sub(3) * 2
    }

    fn title(&self, shown: &RowText) -> String {
        if self.depth == 1 {
            return ORANGE
                .apply_to(format!("{:>GUTTER$}", shown.name))
                .to_string();
        }

        let corner = if self.depth > 2 { "└ " } else { "" };
        let note = shown.note.as_ref().map(|note| format!(" {note}"));

        format!(
            "{:indent$}{}{}{}",
            "",
            DARK_GRAY.apply_to(corner),
            WHITE.apply_to(&shown.name),
            GRAY.apply_to(note.unwrap_or_default()),
            indent = self.indent()
        )
    }

    fn message(&self, shown: &RowText) -> String {
        let mut message = String::new();
        if !shown.bytes.is_empty() {
            let _ = write!(message, " {}", GRAY.apply_to(&shown.bytes));
        }

        let width = usize::from(Term::stderr().size().1).min(MAX_WIDTH);
        let room = width.saturating_sub(self.indent() + 4);
        for line in &shown.output {
            let _ = write!(
                message,
                "\n{:indent$}{} {}",
                "",
                DARK_GRAY.apply_to("│"),
                GRAY.apply_to(truncate_str(line, room, "")),
                indent = self.indent() + 2
            );
        }

        message
    }
}

impl Drop for ProgressRow {
    fn drop(&mut self) {
        self.bar.finish_and_clear();
        if let Some(parent) = &self.delayed.parent {
            parent.bar.inc(1);
        }
    }
}
