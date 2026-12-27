use std::{
    fs::Metadata,
    io,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileStamp {
    length: u64,
    modified: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    inode: Option<Inode>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Inode {
    number: u64,
    // A program can set a file's modified time, but not its change time.
    changed: i64,
}

impl FileStamp {
    pub fn of(found: &Metadata) -> io::Result<Self> {
        Ok(Self {
            length: found.len(),
            modified: nanoseconds(found.modified()?),
            inode: Inode::of(found),
        })
    }

    // File times move in steps (a clock tick, 2 s on FAT), so two changes in one step share a time.
    pub fn shows_any_change_since(&self, saved: SystemTime) -> bool {
        let saved = nanoseconds(saved);

        self.inode
            .is_some_and(|inode| self.modified < saved && inode.changed < saved)
    }
}

impl Inode {
    #[cfg(unix)]
    fn of(found: &Metadata) -> Option<Self> {
        use std::os::unix::fs::MetadataExt;

        Some(Self {
            number: found.ino(),
            changed: found
                .ctime()
                .saturating_mul(1_000_000_000)
                .saturating_add(found.ctime_nsec()),
        })
    }

    #[cfg(not(unix))]
    fn of(_found: &Metadata) -> Option<Self> {
        None
    }
}

fn nanoseconds(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(after) => i64::try_from(after.as_nanos()).unwrap_or(i64::MAX),
        Err(before) => {
            i64::try_from(before.duration().as_nanos()).map_or(i64::MIN, |before| -before)
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_stamp_from_the_same_moment_as_the_save_cannot_show_a_later_change() {
        let file = tempfile::NamedTempFile::new().expect("a temp file");
        let found = file.as_file().metadata().expect("the file");
        let stamp = FileStamp::of(&found).expect("a stamp");
        let written = found.modified().expect("the time of the file");

        assert!(!stamp.shows_any_change_since(written));
        assert!(stamp.shows_any_change_since(SystemTime::now() + Duration::from_secs(1)));
    }
}
