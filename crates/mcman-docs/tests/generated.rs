use mcman_docs::{docs_directory, outdated_files, REGENERATE};

#[test]
fn generated_docs_are_up_to_date() {
    let outdated = outdated_files(&docs_directory()).expect("docs can be read");
    let listed: Vec<String> = outdated
        .iter()
        .map(|file| format!("  docs/{}", file.display()))
        .collect();

    assert!(
        outdated.is_empty(),
        "these generated docs are out of date:\n{}\nregenerate them with `{REGENERATE}`",
        listed.join("\n")
    );
}
