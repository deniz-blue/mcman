use mcman_kdl::{DescribedEntry, Position, ValueKind};

use crate::markdown::{code, prose, table};

pub fn options(entries: &[DescribedEntry]) -> String {
    if entries.is_empty() {
        return String::new();
    }

    let rows = entries.iter().map(|entry| {
        vec![
            written_as(entry),
            prose(entry.entry.meaning),
            without_it(entry),
        ]
    });
    let mut blocks = vec![table(&["Add", "Use it to", "Without it"], rows)];
    blocks.extend(entries.iter().filter_map(choice_table));

    blocks.join("\n")
}

fn choice_table(entry: &DescribedEntry) -> Option<String> {
    let ValueKind::OneOf(choices) = entry.entry.values else {
        return None;
    };

    let is_named =
        |name: &str| entry.entry.meaning.contains(&code(name)) || entry.entry.default == Some(name);
    if choices.iter().all(|choice| is_named(choice.name)) {
        return None;
    }

    let rows = choices
        .iter()
        .map(|choice| vec![code(choice.name), prose(choice.meaning)]);

    Some(table(&[&code(entry.entry.name), "Means"], rows))
}

fn written_as(entry: &DescribedEntry) -> String {
    let name = entry.entry.name;

    match entry.position {
        Position::Argument(_) | Position::ArgumentOrProperty(_) => code(&format!("<{name}>")),
        Position::Property => code(&format!("{name}=")),
    }
}

fn without_it(entry: &DescribedEntry) -> String {
    match entry.required {
        true => "required".to_owned(),
        false => prose(entry.entry.default.unwrap_or("")),
    }
}
