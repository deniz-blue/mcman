use mcman_io::relative_path::RelativePath;
use mcman_kdl::{EntryDescription, Reader};

const OLD_PROPERTY: &str = "path";

pub(super) fn read_filename(
    reader: &mut Reader,
    described: &'static EntryDescription,
) -> Option<RelativePath> {
    let old = reader
        .old_property(OLD_PROPERTY)
        .and_then(|value| value.as_string());
    let (property, reason, written) = match old {
        Some(path) => (OLD_PROPERTY, "`path=` is now `filename=`", path.to_owned()),
        None => (
            described.name,
            "`filename=` takes a name only, folders go in `dir`",
            reader.property(described)?,
        ),
    };
    let path = RelativePath::parse(&written)
        .map_err(|error| reader.reject(error.to_string()))
        .ok()?;
    if path.file_name().is_none() {
        reader.reject(format!("`{property}=` needs a file name"));
        return None;
    }

    let name = path.without_parent();
    let folder = path.parent().filter(|folder| !folder.is_root());
    if old.is_some() || folder.is_some() {
        if let Some(entry) = reader.rewrite_line(reason).entry_mut(property) {
            entry.set_name(Some(described.name));
            entry.set_value(name.to_string());
            entry.clear_format();
        }
        if let Some(folder) = folder {
            reader.move_line_into_folder(folder.to_string());
        }
    }

    Some(name)
}
