mod format;
mod row;
mod screen;
mod task;

pub use format::bytes;
pub use task::{Amount, Outcome, TaskHandle, TaskReporter};

#[cfg(test)]
mod tests {
    use std::{thread::sleep, time::Duration};

    use indicatif::{InMemoryTerm, MultiProgress, ProgressDrawTarget};

    use super::*;

    #[test]
    fn a_phase_counts_its_tasks_and_finished_ones_are_printed_above() {
        let terminal = InMemoryTerm::new(20, 100);
        let target = ProgressDrawTarget::term_like(Box::new(terminal.clone()));
        let reporter = TaskReporter::drawing_on(MultiProgress::with_draw_target(target));

        let phase = reporter.task("Preparing");
        let jar = phase.task("sodium.jar");
        jar.set_progress(1024, Some(2048));
        let package = phase.task("package made");
        package.annotate("(client)");
        let command = package.task("sh noise.sh");
        command.append_output("step 1\tof 2");
        jar.finish(Outcome::Downloaded, Some(Amount::Bytes(2048)));
        sleep(Duration::from_millis(100));
        command.append_output("step 2 of 2");

        let shown = terminal.contents();
        let lines: Vec<&str> = shown.lines().map(str::trim_end).collect();
        assert_eq!(lines[0], "  Downloaded sodium.jar 2.0 KB");
        assert!(lines[1].starts_with("   Preparing "), "{lines:?}");
        assert!(lines[1].contains(" 1/2 "), "{lines:?}");
        assert!(lines[2].starts_with("  package made (client)"), "{lines:?}");
        assert!(lines[2].ends_with(" 0/1"), "{lines:?}");
        assert!(lines[3].starts_with("  └ sh noise.sh"), "{lines:?}");
        assert_eq!(lines[4..], ["    │ step 1 of 2", "    │ step 2 of 2"]);
    }
}
