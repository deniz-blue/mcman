use std::collections::VecDeque;
use std::time::Instant;

use indexmap::IndexMap;

use crate::output::task::{Progress, TaskId};

const OUTPUT_KEEP: usize = 20;

pub struct TaskEntry {
    pub parent: Option<TaskId>,
    pub name: String,
    pub progress: Option<Progress>,
    pub output: VecDeque<String>,
    pub started: Instant,
    pub done: bool,
}

#[derive(Default)]
pub struct TaskTree {
    entries: IndexMap<TaskId, TaskEntry>,
}

impl TaskTree {
    pub fn create(&mut self, id: TaskId, parent: Option<TaskId>, name: String) {
        self.entries.insert(
            id,
            TaskEntry {
                parent,
                name,
                progress: None,
                output: VecDeque::new(),
                started: Instant::now(),
                done: false,
            },
        );
    }

    pub fn set_progress(&mut self, id: TaskId, progress: Progress) {
        if let Some(entry) = self.at(id) {
            entry.progress = Some(progress);
        }
    }

    pub fn line(&mut self, id: TaskId, text: String) {
        let Some(entry) = self.at(id) else { return };

        entry.output.push_back(printable(&text));
        while entry.output.len() > OUTPUT_KEEP {
            entry.output.pop_front();
        }
    }

    pub fn name(&self, id: TaskId) -> Option<&str> {
        Some(self.entries.get(&id)?.name.as_str())
    }

    pub fn finish(&mut self, id: TaskId) {
        if let Some(entry) = self.at(id) {
            entry.done = true;
            entry.output.clear();
        }
    }

    pub fn children(&self, parent: Option<TaskId>) -> impl Iterator<Item = (TaskId, &TaskEntry)> {
        self.entries
            .iter()
            .filter_map(move |(&id, entry)| (entry.parent == parent).then_some((id, entry)))
    }

    pub fn counts(&self, id: TaskId) -> Option<(usize, usize)> {
        let mut total = 0;
        let mut done = 0;

        for (_, entry) in self.children(Some(id)) {
            total += 1;
            done += usize::from(entry.done);
        }

        (total > 0).then_some((done, total))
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
