use indicatif::MultiProgress;

use crate::{row::ProgressRow, screen::Screen};

#[derive(Clone, Copy, Debug, PartialEq, Eq, strum::Display)]
pub enum Outcome {
    Skipped,
    Resolved,
    Fetched,
    Extracted,
    Built,
    Downloaded,
    Uploaded,
    Removed,
    Kept,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Amount {
    Bytes(u64),
    Files(usize),
}

pub struct TaskReporter {
    screen: Option<Screen>,
}

impl TaskReporter {
    pub fn open() -> Self {
        Self::drawing_on(MultiProgress::new())
    }

    pub(crate) fn drawing_on(bars: MultiProgress) -> Self {
        Self {
            screen: Some(Screen::new(bars)),
        }
    }

    pub fn silent() -> Self {
        Self { screen: None }
    }

    pub fn task(&self, name: impl Into<String>) -> TaskHandle {
        TaskHandle {
            row: self
                .screen
                .as_ref()
                .map(|screen| ProgressRow::open(screen, None, name.into())),
        }
    }

    pub fn warn(&self, text: impl Into<String>) {
        if let Some(screen) = &self.screen {
            screen.warn(&text.into());
        }
    }
}

pub struct TaskHandle {
    row: Option<ProgressRow>,
}

impl TaskHandle {
    pub fn silent() -> Self {
        Self { row: None }
    }

    pub fn task(&self, name: impl Into<String>) -> Self {
        Self {
            row: self.row.as_ref().map(|row| row.child(name.into())),
        }
    }

    pub fn annotate(&self, text: impl Into<String>) {
        if let Some(row) = &self.row {
            row.change(|shown| shown.note = Some(text.into()));
        }
    }

    pub fn rename(&self, name: impl Into<String>) {
        if let Some(row) = &self.row {
            row.change(|shown| shown.name = name.into());
        }
    }

    pub fn set_progress(&self, done: u64, total: Option<u64>) {
        if let Some(row) = &self.row {
            row.set_progress(done, total);
        }
    }

    pub fn append_output(&self, text: impl Into<String>) {
        if let Some(row) = &self.row {
            row.append_output(&text.into());
        }
    }

    pub fn warn(&self, text: impl Into<String>) {
        if let Some(row) = &self.row {
            row.screen.warn(&text.into());
        }
    }

    pub fn finish(self, outcome: Outcome, amount: Option<Amount>) {
        if let Some(row) = &self.row {
            row.print_finished(outcome, amount);
        }
    }

    pub fn finish_target(self, label: impl Into<String>, size: Amount, folder: impl Into<String>) {
        if let Some(row) = &self.row {
            let folder = format!("  {}", folder.into());
            row.screen
                .print(&Outcome::Built.line(&label.into(), Some(size), &folder));
        }
    }
}
