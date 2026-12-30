use std::future::Future;

use futures::{stream, FutureExt, StreamExt};

pub fn join_at_most<Task: Future>(
    limit: usize,
    tasks: impl IntoIterator<Item = Task>,
) -> impl Future<Output = Vec<Task::Output>> {
    let numbered: Vec<_> = tasks
        .into_iter()
        .enumerate()
        .map(|(position, task)| task.map(move |output| (position, output)))
        .collect();

    async move {
        let mut finished: Vec<(usize, Task::Output)> = stream::iter(numbered)
            .buffer_unordered(limit)
            .collect()
            .await;
        finished.sort_unstable_by_key(|(position, _)| *position);

        finished.into_iter().map(|(_, output)| output).collect()
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, time::Duration};

    use tokio::time::{sleep, Instant};

    use super::*;

    #[tokio::test(start_paused = true)]
    async fn a_new_task_starts_as_soon_as_any_one_finishes() {
        const LIMIT: usize = 3;
        let lasting = [100, 1, 2, 3, 50, 1, 1, 80, 4, 2];
        let running = Cell::new(0);
        let unfinished = Cell::new(lasting.len());
        let started = Instant::now();

        let tasks = lasting.map(|ticks| {
            let (running, unfinished) = (&running, &unfinished);
            async move {
                running.set(running.get() + 1);
                sleep(Duration::from_secs(ticks)).await;
                running.set(running.get() - 1);
                unfinished.set(unfinished.get() - 1);
                ticks
            }
        });
        let watch = async {
            sleep(Duration::from_millis(500)).await;
            while unfinished.get() > 0 {
                let second = started.elapsed().as_secs();
                assert_eq!(
                    running.get(),
                    LIMIT.min(unfinished.get()),
                    "after {second} s"
                );
                sleep(Duration::from_secs(1)).await;
            }
        };

        let (outputs, ()) = tokio::join!(join_at_most(LIMIT, tasks), watch);

        assert_eq!(outputs, lasting);
    }
}
