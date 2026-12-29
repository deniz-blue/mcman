use std::io::{Seek, Write};

use mcman_io::relative_path::RelativePath;
use zip::{result::ZipResult, write::FileOptions, DateTime, ZipWriter};

pub struct OverrideFile<R> {
    pub path: RelativePath,
    pub contents: R,
    pub executable: bool,
}

pub(crate) fn start_entry(
    archive: &mut ZipWriter<impl Write + Seek>,
    name: &str,
    executable: bool,
) -> ZipResult<()> {
    let options = FileOptions::default().last_modified_time(DateTime::default());
    let options = if executable {
        options.unix_permissions(0o755)
    } else {
        options
    };

    archive.start_file(name, options)
}
