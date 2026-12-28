use std::ops::ControlFlow;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use ratatui::text::Line;

use crate::{
    finished::{finished_line, noted, target_line},
    renderer::{ProgressRenderer, DEFAULT_WIDTH},
    row,
    task::Event,
    task_rows::visible_rows,
    tree::TaskTree,
};

const FRAME: Duration = Duration::from_millis(80);

pub fn run(incoming: &Receiver<Event>) {
    let mut renderer = ProgressRenderer::open();
    let mut tree = TaskTree::default();
    let mut finished = Vec::new();
    let started = Instant::now();

    while receive_events(&mut tree, &mut finished, incoming).is_continue() {
        let tick = (started.elapsed().as_millis() / FRAME.as_millis()) as usize;
        let rows = visible_rows(&tree);

        print_finished(&mut renderer, &mut finished);
        renderer.draw(rows.len() as u16, |area, buf| {
            row::draw_rows(&rows, tick, area, buf);
        });
    }

    print_finished(&mut renderer, &mut finished);
}

fn print_finished(renderer: &mut ProgressRenderer, finished: &mut Vec<Line<'static>>) {
    renderer.print(finished);
    finished.clear();
}

fn receive_events(
    tree: &mut TaskTree,
    finished: &mut Vec<Line<'static>>,
    incoming: &Receiver<Event>,
) -> ControlFlow<()> {
    match incoming.recv_timeout(FRAME) {
        Ok(event) => apply(tree, finished, event)?,
        Err(RecvTimeoutError::Timeout) => return ControlFlow::Continue(()),
        Err(RecvTimeoutError::Disconnected) => return ControlFlow::Break(()),
    }

    while let Ok(event) = incoming.try_recv() {
        apply(tree, finished, event)?;
    }

    ControlFlow::Continue(())
}

fn warning_lines(text: &str) -> Vec<Line<'static>> {
    textwrap::wrap(&format!("warning: {text}"), usize::from(DEFAULT_WIDTH))
        .into_iter()
        .map(|line| Line::from(line.into_owned()))
        .collect()
}

fn apply(tree: &mut TaskTree, finished: &mut Vec<Line<'static>>, event: Event) -> ControlFlow<()> {
    match event {
        Event::Create { id, parent, name } => tree.create(id, parent, name),
        Event::Note { id, text } => tree.annotate(id, text),
        Event::Rename { id, name } => tree.rename(id, name),
        Event::Finish {
            id,
            outcome,
            amount,
        } => {
            if let Some(name) = tree.name(id) {
                let mut line = finished_line(outcome, name, amount);
                if let Some(note) = tree.note(id) {
                    line.spans.push(noted(note));
                }
                finished.push(line);
            }
            tree.finish(id);
        }
        Event::FinishTarget {
            id,
            label,
            size,
            folder,
        } => {
            finished.push(target_line(&label, size, &folder));
            tree.finish(id);
        }
        Event::Progress { id, progress } => tree.set_progress(id, progress),
        Event::Output { id, text } => tree.append_output(id, &text),
        Event::Abandon { id } => tree.finish(id),
        Event::Warning { text } => finished.extend(warning_lines(&text)),
        Event::Close => return ControlFlow::Break(()),
    }

    ControlFlow::Continue(())
}
