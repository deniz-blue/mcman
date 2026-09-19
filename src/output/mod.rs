mod block;
mod format;
mod row;
mod spinner;
mod task;
mod terminal;
mod tree;

pub use format::bytes as format_bytes;
pub use task::{Emphasis, Progress, Tag, Task, TaskReporter};

pub const SKIPPED: Tag = Tag::new("Skipped", Emphasis::Muted);
pub const RESOLVED: Tag = Tag::new("Resolved", Emphasis::Accent);
pub const FETCHED: Tag = Tag::new("Fetched", Emphasis::Accent);
pub const BUILT: Tag = Tag::new("Built", Emphasis::Accent);
pub const DOWNLOADED: Tag = Tag::new("Downloaded", Emphasis::Accent);
pub const COPIED: Tag = Tag::new("Copied", Emphasis::Accent);
pub const LINKED: Tag = Tag::new("Linked", Emphasis::Accent);
