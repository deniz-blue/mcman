use std::collections::{HashSet, VecDeque};
use std::time::{Duration, Instant};

use indexmap::IndexMap;

use crate::task::{Progress, TaskId};

const OUTPUT_KEEP: usize = 20;
const SHOW_AFTER: Duration = Duration::from_millis(200);

pub struct TaskEntry {
    pub parent: Option<TaskId>,
    pub name: String,
    pub note: Option<String>,
    pub progress: Option<Progress>,
    pub output: VecDeque<String>,
    pub started: Instant,
    pub done: bool,
    pub row: usize,
    row_is_on_screen: bool,
}

impl TaskEntry {
    pub fn is_worth_drawing(&self, has_children: bool) -> bool {
        self.row_is_on_screen
            || has_children
            || self.progress.is_some()
            || !self.output.is_empty()
            || self.started.elapsed() >= SHOW_AFTER
    }
}

#[derive(Clone, Copy)]
pub struct ChildCounts {
    pub done: usize,
    pub total: usize,
}

#[derive(Default)]
pub struct TaskTree {
    entries: IndexMap<TaskId, TaskEntry>,
}

impl TaskTree {
    pub fn annotate(&mut self, id: TaskId, note: String) {
        if let Some(entry) = self.entries.get_mut(&id) {
            entry.note = Some(note);
        }
    }

    pub fn rename(&mut self, id: TaskId, name: String) {
        if let Some(entry) = self.entries.get_mut(&id) {
            entry.name = name;
        }
    }

    pub fn create(&mut self, id: TaskId, parent: Option<TaskId>, name: String) {
        let row = self.first_free_row(parent);
        let row_is_on_screen = self
            .children(parent)
            .any(|(_, sibling)| sibling.row == row && sibling.row_is_on_screen);

        self.entries.insert(
            id,
            TaskEntry {
                parent,
                name,
                note: None,
                progress: None,
                output: VecDeque::new(),
                started: Instant::now(),
                done: false,
                row,
                row_is_on_screen,
            },
        );
    }

    pub fn set_progress(&mut self, id: TaskId, progress: Progress) {
        if let Some(entry) = self.at(id) {
            entry.progress = Some(progress);
        }
    }

    pub fn append_output(&mut self, id: TaskId, text: &str) {
        let Some(entry) = self.at(id) else { return };

        entry.output.push_back(printable(text));
        while entry.output.len() > OUTPUT_KEEP {
            entry.output.pop_front();
        }
    }

    pub fn note(&self, id: TaskId) -> Option<&str> {
        self.entries.get(&id)?.note.as_deref()
    }

    pub fn name(&self, id: TaskId) -> Option<&str> {
        Some(self.entries.get(&id)?.name.as_str())
    }

    pub fn finish(&mut self, id: TaskId) {
        let has_children = self.children(Some(id)).next().is_some();
        if let Some(entry) = self.at(id) {
            entry.row_is_on_screen = entry.is_worth_drawing(has_children);
            entry.done = true;
            entry.output.clear();
        }
    }

    pub fn children(&self, parent: Option<TaskId>) -> impl Iterator<Item = (TaskId, &TaskEntry)> {
        self.entries
            .iter()
            .filter_map(move |(&id, entry)| (entry.parent == parent).then_some((id, entry)))
    }

    pub fn child_counts(&self, id: TaskId) -> Option<ChildCounts> {
        let mut counts = ChildCounts { done: 0, total: 0 };

        for (_, entry) in self.children(Some(id)) {
            counts.total += 1;
            counts.done += usize::from(entry.done);
        }

        (counts.total > 0).then_some(counts)
    }

    fn first_free_row(&self, parent: Option<TaskId>) -> usize {
        let taken: HashSet<usize> = self
            .children(parent)
            .filter(|(_, sibling)| !sibling.done)
            .map(|(_, sibling)| sibling.row)
            .collect();

        (0..=taken.len())
            .find(|row| !taken.contains(row))
            .unwrap_or_default()
    }

    fn at(&mut self, id: TaskId) -> Option<&mut TaskEntry> {
        self.entries.get_mut(&id)
    }
}

fn printable(text: &str) -> String {
    text.chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect()
}
