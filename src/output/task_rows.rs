use std::time::Duration;

use crate::output::{
    task::TaskId,
    tree::{ChildCounts, TaskEntry, TaskTree},
};

const BLOCK_ROWS: usize = 13;
const OUTPUT_SHOW: usize = 4;
const SHOW_AFTER: Duration = Duration::from_millis(200);

pub enum TaskRow<'a> {
    Blank,
    Entry {
        entry: &'a TaskEntry,
        depth: usize,
        counts: Option<ChildCounts>,
    },
    Output {
        text: &'a str,
        depth: usize,
    },
}

pub fn visible_rows(tree: &TaskTree) -> Vec<TaskRow<'_>> {
    let mut rows = Vec::new();
    collect(tree, None, 1, &mut rows);

    if rows.is_empty() {
        return rows;
    }

    rows.insert(0, TaskRow::Blank);
    rows.truncate(BLOCK_ROWS);

    rows
}

fn collect<'a>(
    tree: &'a TaskTree,
    parent: Option<TaskId>,
    depth: usize,
    rows: &mut Vec<TaskRow<'a>>,
) {
    for (id, entry) in tree.children(parent) {
        let counts = tree.child_counts(id);

        let idle = entry.progress.is_none() && entry.output.is_empty() && counts.is_none();

        if entry.done || (idle && entry.started.elapsed() < SHOW_AFTER) {
            continue;
        }

        rows.push(TaskRow::Entry {
            entry,
            depth,
            counts,
        });

        let tail = entry.output.len().saturating_sub(OUTPUT_SHOW);
        rows.extend(
            entry
                .output
                .iter()
                .skip(tail)
                .map(|text| TaskRow::Output { text, depth }),
        );

        collect(tree, Some(id), depth + 1, rows);
    }
}
