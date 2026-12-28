use std::sync::{
    atomic::{AtomicUsize, Ordering},
    mpsc::{self, Sender},
    Arc,
};
use std::thread::JoinHandle;

use crate::terminal;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TaskId(pub usize);

#[derive(Clone, Copy)]
pub struct Progress {
    pub done: u64,
    pub total: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

pub enum Event {
    Create {
        id: TaskId,
        parent: Option<TaskId>,
        name: String,
    },
    Note {
        id: TaskId,
        text: String,
    },
    Rename {
        id: TaskId,
        name: String,
    },
    Finish {
        id: TaskId,
        outcome: Outcome,
        amount: Option<Amount>,
    },
    FinishTarget {
        id: TaskId,
        label: String,
        size: Amount,
        folder: String,
    },
    Progress {
        id: TaskId,
        progress: Progress,
    },
    Output {
        id: TaskId,
        text: String,
    },
    Abandon {
        id: TaskId,
    },
    Warning {
        text: String,
    },
    Close,
}

struct Channel {
    events: Sender<Event>,
    next_id: AtomicUsize,
}

impl Channel {
    fn send(&self, event: Event) {
        let _ = self.events.send(event);
    }
}

pub struct TaskReporter {
    channel: Arc<Channel>,
    thread: Option<JoinHandle<()>>,
}

impl TaskReporter {
    pub fn open() -> Self {
        let (events, incoming) = mpsc::channel();

        Self {
            channel: Arc::new(Channel {
                events,
                next_id: AtomicUsize::new(0),
            }),
            thread: Some(std::thread::spawn(move || terminal::run(&incoming))),
        }
    }

    pub fn silent() -> Self {
        let (events, _) = mpsc::channel();

        Self {
            channel: Arc::new(Channel {
                events,
                next_id: AtomicUsize::new(0),
            }),
            thread: None,
        }
    }

    pub fn task(&self, name: impl Into<String>) -> TaskHandle {
        TaskHandle::open(&self.channel, None, name.into())
    }

    pub fn warn(&self, text: impl Into<String>) {
        self.channel.send(Event::Warning { text: text.into() });
    }
}

impl Drop for TaskReporter {
    fn drop(&mut self) {
        self.channel.send(Event::Close);

        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub struct TaskHandle {
    reported: Option<ReportedTask>,
    finished: bool,
}

struct ReportedTask {
    channel: Arc<Channel>,
    id: TaskId,
}

impl TaskHandle {
    pub fn silent() -> TaskHandle {
        TaskHandle {
            reported: None,
            finished: false,
        }
    }

    fn open(channel: &Arc<Channel>, parent: Option<TaskId>, name: String) -> TaskHandle {
        let id = TaskId(channel.next_id.fetch_add(1, Ordering::Relaxed));
        channel.send(Event::Create { id, parent, name });

        TaskHandle {
            reported: Some(ReportedTask {
                channel: Arc::clone(channel),
                id,
            }),
            finished: false,
        }
    }

    pub fn task(&self, name: impl Into<String>) -> TaskHandle {
        match &self.reported {
            Some(task) => TaskHandle::open(&task.channel, Some(task.id), name.into()),
            None => TaskHandle::silent(),
        }
    }

    pub fn annotate(&self, text: impl Into<String>) {
        let text = text.into();
        self.send(|id| Event::Note { id, text });
    }

    pub fn rename(&self, name: impl Into<String>) {
        let name = name.into();
        self.send(|id| Event::Rename { id, name });
    }

    pub fn set_progress(&self, done: u64, total: Option<u64>) {
        self.send(|id| Event::Progress {
            id,
            progress: Progress { done, total },
        });
    }

    pub fn append_output(&self, text: impl Into<String>) {
        self.send(|id| Event::Output {
            id,
            text: text.into(),
        });
    }

    pub fn warn(&self, text: impl Into<String>) {
        let text = text.into();
        self.send(|_| Event::Warning { text });
    }

    pub fn finish(mut self, outcome: Outcome, amount: Option<Amount>) {
        self.send(|id| Event::Finish {
            id,
            outcome,
            amount,
        });
        self.finished = true;
    }

    pub fn finish_target(
        mut self,
        label: impl Into<String>,
        size: Amount,
        folder: impl Into<String>,
    ) {
        let (label, folder) = (label.into(), folder.into());
        self.send(|id| Event::FinishTarget {
            id,
            label,
            size,
            folder,
        });
        self.finished = true;
    }

    fn send(&self, event: impl FnOnce(TaskId) -> Event) {
        if let Some(task) = &self.reported {
            task.channel.send(event(task.id));
        }
    }
}

impl Drop for TaskHandle {
    fn drop(&mut self) {
        if !self.finished {
            self.send(|id| Event::Abandon { id });
        }
    }
}
