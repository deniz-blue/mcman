pub fn capitalized(text: &str) -> String {
    let mut characters = text.chars();

    match characters.next() {
        Some(first) => first.to_uppercase().chain(characters).collect(),
        None => String::new(),
    }
}

pub fn sentence(text: &str) -> String {
    format!("{}.", capitalized(&prose(text)))
}

// VitePress compiles a page as a Vue template, so a bare `<` or `{{` in prose breaks the build.
pub fn prose(text: &str) -> String {
    text.replace('<', "&lt;").replace("{{", "&#123;{")
}

pub fn code(text: &str) -> String {
    format!("`{text}`")
}

pub fn table(headers: &[&str], rows: impl IntoIterator<Item = Vec<String>>) -> String {
    let divider = vec!["---"; headers.len()];
    let lines = [headers.join(" | "), divider.join(" | ")]
        .into_iter()
        .chain(rows.into_iter().map(|row| {
            let cells: Vec<String> = row.iter().map(|cell| cell.replace('|', "\\|")).collect();
            cells.join(" | ")
        }));

    lines.map(|line| format!("| {line} |\n")).collect()
}

pub fn fenced(language: &str, text: &str) -> String {
    format!("```{language}\n{}\n```\n", text.trim_end())
}
