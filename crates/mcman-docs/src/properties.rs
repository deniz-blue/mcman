use mcman_kdl::{DescribedEntry, Position};

use crate::markdown::{code, prose, table};

pub fn options(entries: &[DescribedEntry]) -> String {
    if entries.is_empty() {
        return String::new();
    }

    let rows = entries.iter().map(|entry| {
        vec![
            written_as(entry),
            prose(entry.entry.meaning),
            default_cell(entry),
        ]
    });

    table(&["Option", "Description", "Default"], rows)
}

fn written_as(entry: &DescribedEntry) -> String {
    let name = entry.entry.name;

    match entry.position {
        Position::Argument(_) | Position::ArgumentOrProperty(_) => code(&format!("<{name}>")),
        Position::Property => code(&format!("{name}=")),
    }
}

fn default_cell(entry: &DescribedEntry) -> String {
    match entry.required {
        true => "required".to_owned(),
        false => prose(entry.entry.default.unwrap_or("")),
    }
}
