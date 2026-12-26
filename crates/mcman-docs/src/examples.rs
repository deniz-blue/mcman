use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub struct Example {
    pub file: PathBuf,
    pub text: String,
}

pub fn snippets_directory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("snippets")
}

pub fn example_of(page_key: &str) -> io::Result<Option<Example>> {
    let file = snippets_directory().join(format!("{page_key}.kdl"));

    match fs::read_to_string(&file) {
        Ok(text) => Ok(Some(Example { file, text })),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub fn every_example() -> io::Result<Vec<Example>> {
    files_with_extension(&snippets_directory(), "kdl")?
        .into_iter()
        .map(|file| {
            Ok(Example {
                text: fs::read_to_string(&file)?,
                file,
            })
        })
        .collect()
}

pub fn page_files(docs: &Path) -> io::Result<Vec<PathBuf>> {
    files_with_extension(docs, "md")
}

pub fn command_examples() -> io::Result<Vec<String>> {
    let mut lines = Vec::new();

    for file in files_with_extension(&snippets_directory(), "sh")? {
        let text = fs::read_to_string(file)?;
        lines.extend(
            text.lines()
                .filter(|line| !words_of(line).is_empty())
                .map(str::to_owned),
        );
    }

    Ok(lines)
}

pub fn words_of(command_line: &str) -> Vec<&str> {
    command_line
        .split_whitespace()
        .take_while(|word| !word.starts_with('#'))
        .collect()
}

fn files_with_extension(folder: &Path, extension: &str) -> io::Result<Vec<PathBuf>> {
    let mut files = files_under(folder)?;
    files.retain(|file| file.extension().is_some_and(|found| found == extension));
    files.sort();

    Ok(files)
}

pub(crate) fn files_under(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();

    if !folder.is_dir() {
        return Ok(files);
    }

    for entry in fs::read_dir(folder)? {
        let path = entry?.path();

        if path.is_dir() {
            if path.file_name().is_some_and(|name| name != "node_modules") {
                files.extend(files_under(&path)?);
            }
        } else {
            files.push(path);
        }
    }

    Ok(files)
}
