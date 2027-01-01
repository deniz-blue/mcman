use std::io::Write;
use std::sync::{
    mpsc::{self, Sender},
    Arc, Once,
};
use std::thread;
use std::time::{Duration, Instant};

use console::{strip_ansi_codes, Style};
use indicatif::{MultiProgress, ProgressBar};

use crate::{
    named_colors::{Rgb, OUTPUT_DETAIL, OUTPUT_GUIDE, OUTPUT_NAME, OUTPUT_PROGRESS},
    task::{Amount, Outcome},
};

pub const GUTTER: usize = 12;
const WARNING_WIDTH: usize = 72;
const SHOW_AFTER: Duration = Duration::from_millis(200);
const FRAME: Duration = Duration::from_millis(80);

const fn printed_in((red, green, blue): Rgb) -> Style {
    Style::new().for_stderr().true_color(red, green, blue)
}

pub const NAME_STYLE: Style = printed_in(OUTPUT_NAME);
pub const DETAIL_STYLE: Style = printed_in(OUTPUT_DETAIL);
pub const GUIDE_STYLE: Style = printed_in(OUTPUT_GUIDE);
pub const PROGRESS_STYLE: Style = printed_in(OUTPUT_PROGRESS);

pub struct DelayedBar {
    pub bar: ProgressBar,
    pub parent: Option<Arc<DelayedBar>>,
    added: Once,
}

impl DelayedBar {
    pub fn new(bar: ProgressBar, parent: Option<Arc<DelayedBar>>) -> Arc<Self> {
        Arc::new(Self {
            bar,
            parent,
            added: Once::new(),
        })
    }

    fn add_to(&self, bars: &MultiProgress) {
        self.added.call_once(|| {
            if let Some(parent) = &self.parent {
                parent.add_to(bars);
            }
            match &self.parent {
                Some(parent) if parent.parent.is_some() => {
                    bars.insert_after(&parent.bar, self.bar.clone())
                }
                _ => bars.add(self.bar.clone()),
            };
            if !bars.is_hidden() {
                self.bar.enable_steady_tick(FRAME);
            }
        });
    }
}

#[derive(Clone)]
pub struct Screen {
    bars: MultiProgress,
    waiting: Sender<(Instant, Arc<DelayedBar>)>,
}

impl Screen {
    pub fn new(bars: MultiProgress) -> Self {
        let (waiting, queued) = mpsc::channel::<(Instant, Arc<DelayedBar>)>();
        let shown_on = bars.clone();
        thread::spawn(move || {
            for (due, delayed) in queued {
                thread::sleep(due.saturating_duration_since(Instant::now()));
                if !delayed.bar.is_finished() {
                    delayed.add_to(&shown_on);
                }
            }
        });

        Self { bars, waiting }
    }

    pub fn add_later(&self, delayed: Arc<DelayedBar>) {
        let _ = self.waiting.send((Instant::now() + SHOW_AFTER, delayed));
    }

    pub fn print(&self, line: &str) {
        if self.bars.is_hidden() {
            let _ = writeln!(std::io::stderr(), "{}", strip_ansi_codes(line).trim_end());
        } else {
            let _ = self.bars.println(line);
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
            Self::Skipped => DETAIL_STYLE,
            _ => PROGRESS_STYLE,
        };
        let label = colour.apply_to(format!("{:>GUTTER$}", self.to_string()));
        let amount = amount
            .map(|amount| format!(" {amount}"))
            .unwrap_or_default();

        format!(
            "{label} {}{}",
            NAME_STYLE.apply_to(name),
            DETAIL_STYLE.apply_to(format!("{amount}{after}"))
        )
    }
}
