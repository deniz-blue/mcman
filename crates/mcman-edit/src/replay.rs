use crate::{EditError, FileContents, FileRewrite};

pub fn replayed(
    change: &FileRewrite,
    disk: Option<&FileContents>,
) -> Result<Option<FileContents>, EditError> {
    let conflict = || EditError::ChangedOnDisk(change.path.display().to_string());

    if disk == change.before.as_ref() || disk == change.after.as_ref() {
        return Ok(change.after.clone());
    }
    let merged = change
        .before
        .as_ref()
        .and_then(FileContents::text)
        .zip(disk.and_then(FileContents::text))
        .zip(change.after.as_ref().and_then(FileContents::text));
    match merged {
        Some(((before, disk), after)) => diffy::merge(before, after, disk)
            .map(|merged| Some(merged.into()))
            .map_err(|_| conflict()),
        None => Err(conflict()),
    }
}
