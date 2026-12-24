use std::collections::BTreeMap;

use crate::{
    task::TaskId,
    tree::{ChildCounts, TaskEntry, TaskTree},
};

const BLOCK_ROWS: usize = 13;
const OUTPUT_SHOW: usize = 4;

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
    let drawn: BTreeMap<usize, _> = tree
        .children(parent)
        .filter(|(_, entry)| !entry.done)
        .map(|(id, entry)| (id, entry, tree.child_counts(id)))
        .filter(|(_, entry, counts)| entry.is_worth_drawing(counts.is_some()))
        .map(|drawn| (drawn.1.row, drawn))
        .collect();
    let Some(&last_row) = drawn.keys().next_back() else {
        return;
    };

    for row in 0..=last_row {
        let Some(&(id, entry, counts)) = drawn.get(&row) else {
            rows.push(TaskRow::Blank);
            continue;
        };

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task::Progress;

    const PHASE: TaskId = TaskId(0);

    fn drawn(tree: &TaskTree) -> Vec<String> {
        visible_rows(tree)
            .iter()
            .map(|row| match row {
                TaskRow::Blank => String::new(),
                TaskRow::Entry { entry, .. } => entry.name.clone(),
                TaskRow::Output { text, .. } => (*text).to_owned(),
            })
            .collect()
    }

    fn add(tree: &mut TaskTree, id: usize, name: &str) {
        tree.create(TaskId(id), Some(PHASE), name.to_owned());
    }

    fn add_busy(tree: &mut TaskTree, id: usize, name: &str) {
        add(tree, id, name);
        tree.set_progress(
            TaskId(id),
            Progress {
                done: 1,
                total: Some(2),
            },
        );
    }

    #[test]
    fn a_new_task_takes_the_row_of_a_finished_one_and_no_row_moves() {
        let mut tree = TaskTree::default();
        tree.create(PHASE, None, "Preparing".to_owned());
        add_busy(&mut tree, 1, "a");
        add_busy(&mut tree, 2, "b");
        add_busy(&mut tree, 3, "c");

        tree.finish(TaskId(2));
        assert_eq!(drawn(&tree), ["", "Preparing", "a", "", "c"]);

        add(&mut tree, 4, "d");
        assert_eq!(drawn(&tree), ["", "Preparing", "a", "d", "c"]);

        tree.finish(TaskId(1));
        tree.finish(TaskId(4));
        assert_eq!(drawn(&tree), ["", "Preparing", "", "", "c"]);

        add(&mut tree, 5, "e");
        add(&mut tree, 6, "f");
        add(&mut tree, 7, "g");
        assert_eq!(drawn(&tree), ["", "Preparing", "e", "f", "c"]);
    }
}
