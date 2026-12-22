use crate::{EditError, FileChange};

pub fn replayed(
    change: &FileChange,
    disk: Option<&str>,
    exists: bool,
) -> Result<Option<String>, EditError> {
    let conflict = || EditError::ChangedOnDisk(change.path.display().to_string());
    let (before, after) = (change.before.as_deref(), change.after.as_deref());

    if exists && disk.is_none() {
        return Err(conflict());
    }
    if disk == before || disk == after {
        return Ok(change.after.clone());
    }
    match (before, disk, after) {
        (Some(before), Some(disk), Some(after)) => diffy::merge(before, after, disk)
            .map(Some)
            .map_err(|_| conflict()),
        _ => Err(conflict()),
    }
}
