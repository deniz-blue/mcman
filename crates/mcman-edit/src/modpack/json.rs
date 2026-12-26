use serde::{de::DeserializeOwned, Serialize};
use serde_json::{ser::PrettyFormatter, Serializer, Value};

use crate::{files::FilesByPath, line_endings::with_line_endings_of, EditError, FileContents};

fn invalid(path: &str, error: impl std::fmt::Display) -> EditError {
    EditError::Invalid(format!("`{path}`: {error}"))
}

fn text<'a>(files: &'a FilesByPath, path: &str) -> Result<&'a str, EditError> {
    files
        .get(path)
        .and_then(FileContents::text)
        .ok_or_else(|| EditError::Invalid(format!("no `{path}`")))
}

pub(super) fn parsed<T: DeserializeOwned>(files: &FilesByPath, path: &str) -> Result<T, EditError> {
    serde_json::from_str(text(files, path)?).map_err(|error| invalid(path, error))
}

pub(super) fn change<T>(
    files: &mut FilesByPath,
    path: &str,
    change: impl FnOnce(&mut Value) -> Result<T, EditError>,
) -> Result<T, EditError> {
    let old = text(files, path)?;
    let before: Value = serde_json::from_str(old).map_err(|error| invalid(path, error))?;
    let mut after = before.clone();
    let changed = change(&mut after)?;

    if after != before {
        let text = written_like(old, &after).map_err(|error| invalid(path, error))?;
        files.insert(path.to_owned(), FileContents::Text(text));
    }

    Ok(changed)
}

pub(super) fn new_document(value: &impl Serialize) -> Result<String, EditError> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|error| EditError::Invalid(error.to_string()))?;

    Ok(format!("{text}\n"))
}

fn written_like(old: &str, value: &Value) -> serde_json::Result<String> {
    let indent = old
        .lines()
        .nth(1)
        .map(|line| &line[..line.len() - line.trim_start().len()])
        .filter(|indent| !indent.is_empty());
    let mut bytes = Vec::new();
    match indent {
        Some(indent) => {
            let formatter = PrettyFormatter::with_indent(indent.as_bytes());
            value.serialize(&mut Serializer::with_formatter(&mut bytes, formatter))?;
        }
        None => serde_json::to_writer(&mut bytes, value)?,
    }
    let mut text = String::from_utf8_lossy(&bytes).into_owned();
    if old.ends_with('\n') {
        text.push('\n');
    }

    Ok(with_line_endings_of(old, text))
}

pub(super) fn object<'a>(
    value: &'a mut Value,
    path: &str,
) -> Result<&'a mut serde_json::Map<String, Value>, EditError> {
    value
        .as_object_mut()
        .ok_or_else(|| invalid(path, "expected an object"))
}

pub(super) fn array<'a>(value: &'a mut Value, key: &str) -> Result<&'a mut Vec<Value>, EditError> {
    object(value, key)?
        .entry(key)
        .or_insert_with(|| Value::Array(Vec::new()))
        .as_array_mut()
        .ok_or_else(|| invalid(key, "expected a list"))
}
