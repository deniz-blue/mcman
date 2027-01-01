use std::collections::VecDeque;
use std::fmt::Write;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use console::{truncate_str, Term};
use indicatif::{ProgressBar, ProgressStyle};

use crate::{
    format::{byte_fraction, bytes},
    named_colors::{hex, OUTPUT_DETAIL, OUTPUT_GUIDE, OUTPUT_PROGRESS},
    screen::{DelayedBar, Screen, DETAIL_STYLE, GUIDE_STYLE, GUTTER, NAME_STYLE, PROGRESS_STYLE},
    task::{Amount, Outcome},
};

const NAME_COLUMN: usize = 34;
const MAX_WIDTH: usize = 100;
const OUTPUT_SHOW: usize = 4;

#[derive(Clone, Copy)]
enum Indicator {
    Spinner,
    Gauge,
    Count,
}

impl Indicator {
    fn template(self) -> String {
        let done = hex(OUTPUT_PROGRESS);
        let left = hex(OUTPUT_GUIDE);
        let bar = format!("{{bar:28.{done}.on_{left}/{left}.on_{left}}}");

        match self {
            Self::Spinner => format!("{{spinner:.{done}}}"),
            Self::Gauge => bar,
            Self::Count => format!("{bar} {{pos}}/{{len}}"),
        }
    }
}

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
        row.bar.set_style(row.style(Indicator::Spinner));
        row.change(|_| {});
        screen.add_later(delayed);

        row
    }

    pub fn child(&self, name: String) -> Self {
        if self.bar.length().is_none() {
            self.bar.set_style(self.style(Indicator::Count));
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
                self.bar.set_style(self.style(Indicator::Gauge));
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

    fn style(&self, indicator: Indicator) -> ProgressStyle {
        let indicator = indicator.template();
        let template = if self.depth == 1 {
            let detail = hex(OUTPUT_DETAIL);

            format!("{{prefix}} {indicator}{{msg}} {{elapsed:.{detail}}}")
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
            return PROGRESS_STYLE
                .apply_to(format!("{:>GUTTER$}", shown.name))
                .to_string();
        }

        let corner = if self.depth > 2 { "└ " } else { "" };
        let note = shown.note.as_ref().map(|note| format!(" {note}"));

        format!(
            "{:indent$}{}{}{}",
            "",
            GUIDE_STYLE.apply_to(corner),
            NAME_STYLE.apply_to(&shown.name),
            DETAIL_STYLE.apply_to(note.unwrap_or_default()),
            indent = self.indent()
        )
    }

    fn message(&self, shown: &RowText) -> String {
        let mut message = String::new();
        if !shown.bytes.is_empty() {
            let _ = write!(message, " {}", DETAIL_STYLE.apply_to(&shown.bytes));
        }

        let width = usize::from(Term::stderr().size().1).min(MAX_WIDTH);
        let room = width.saturating_sub(self.indent() + 4);
        for line in &shown.output {
            let _ = write!(
                message,
                "\n{:indent$}{} {}",
                "",
                GUIDE_STYLE.apply_to("│"),
                DETAIL_STYLE.apply_to(truncate_str(line, room, "")),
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
