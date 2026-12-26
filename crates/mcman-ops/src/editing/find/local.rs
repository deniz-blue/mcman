use std::path::{Path, PathBuf};

use miette::{IntoDiagnostic, Result, WrapErr};

use crate::editing::{
    find::{FindRequest, Found, Then},
    Candidate, Link, SourceKind,
};

const PACK_FILES: [&str; 2] = ["mcman.kdl", "mcman.lock"];

pub fn url(request: &FindRequest) -> Vec<Found> {
    let link = match Link::read(&request.text) {
        Some(Link::Url(url)) => url,
        _ if request.text.trim().starts_with("http") => request.text.trim().to_owned(),
        _ => return Vec::new(),
    };
    let candidate = Candidate::Url { url: link.clone() };

    match candidate.addon_source() {
        Ok(_) => vec![Found::new(candidate.entry_name(), Then::Add(candidate)).described(link)],
        Err(_) => Vec::new(),
    }
}

fn split(text: &str) -> (&str, &str) {
    match text.rfind('/') {
        Some(slash) => text.split_at(slash + 1),
        None => ("", text),
    }
}

pub fn typed_path(root: &Path, typed: &str) -> PathBuf {
    match (typed.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => Path::new(&home).join(rest),
        _ => root.join(typed),
    }
}

pub fn browse(request: &FindRequest) -> Result<Vec<Found>> {
    let (folder, wanted) = split(request.text.trim());
    let folder = folder.strip_prefix("./").unwrap_or(folder);
    let directory = typed_path(&request.root, folder);
    let listing = std::fs::read_dir(&directory)
        .into_diagnostic()
        .wrap_err_with(|| format!("could not list `{}`", directory.display()))?;
    let lowercase = wanted.to_lowercase();
    let only_folders = request.source == SourceKind::Folder;
    let mut names: Vec<(bool, String)> = listing
        .filter_map(|entry| entry.ok())
        .map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();

            (entry.path().is_dir(), name)
        })
        .filter(|(is_dir, name)| {
            let hidden = name.starts_with('.') && !wanted.starts_with('.');
            let is_pack_file = folder.is_empty() && PACK_FILES.contains(&name.as_str());

            !hidden
                && !is_pack_file
                && (*is_dir || !only_folders)
                && name.to_lowercase().contains(&lowercase)
        })
        .collect();
    names.sort_by_key(|(is_dir, name)| (!is_dir, name.to_lowercase()));

    let this_folder = (only_folders && !folder.is_empty() && wanted.is_empty()).then(|| {
        let path = folder.trim_end_matches('/').to_owned();

        Found::new(
            format!("this folder, {folder}"),
            Then::Add(Candidate::Folder { path }),
        )
    });
    let entries = names.into_iter().map(|(is_dir, name)| {
        let path = format!("{folder}{name}");

        match is_dir {
            true => Found::new(format!("{name}/"), Then::Type(format!("{path}/"))),
            false => Found::new(name, Then::Add(Candidate::File { path })),
        }
    });

    Ok(this_folder.into_iter().chain(entries).collect())
}
