use std::collections::{BTreeMap, HashSet};

use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::AddonSource,
    lockfile::{Entry, File},
    manifest::{Package, PackageSelection},
    platform::Platform,
};

use crate::{error::ProviderError, locking::LockKey};

pub struct PackageOutput<'a> {
    package: &'a Package,
    inputs: Vec<&'a Entry>,
}

impl<'a> PackageOutput<'a> {
    pub fn of(
        package: &'a Package,
        platforms: &[Platform],
        inputs: &'a BTreeMap<String, Entry>,
    ) -> Self {
        let inputs = package
            .inputs
            .iter()
            .filter_map(|input| inputs.get(&input.value.lock_key(platforms)))
            .collect();

        Self { package, inputs }
    }

    pub fn files(&self) -> Result<Vec<File>, ProviderError> {
        Ok(self
            .chosen()?
            .into_iter()
            .map(|file| self.completed_from_inputs(file))
            .collect())
    }

    pub fn completed_from_inputs(&self, file: File) -> File {
        if self.package.build.is_some() {
            return file;
        }
        let found = self.inputs.iter().find_map(|input| {
            let at = input
                .output
                .iter()
                .position(|held| input.directory.join(&held.path) == *file.source())?;

            Some((*input, at))
        });
        let Some((input, at)) = found else {
            return file;
        };
        let held = &input.output[at];

        File {
            url: held.url.clone(),
            checksums: held.checksums.clone(),
            size: held.size,
            addon: input.addon.clone().filter(|_| at == 0),
            ..file
        }
    }

    fn chosen(&self) -> Result<Vec<File>, ProviderError> {
        let selections = &self.package.selections;
        if self.package.build.is_some() {
            let picked = selections
                .iter()
                .map(|selection| File::copied(selection.from.clone(), selection.destination()));

            return written_once(picked.collect(), selected_twice);
        }
        let found: Vec<RelativePath> = self
            .inputs
            .iter()
            .flat_map(|input| {
                let files = input.output.iter();

                files.map(|file| input.directory.join(&file.path))
            })
            .collect();
        if selections.is_empty() {
            let all: Vec<File> = found.into_iter().map(File::at).collect();
            let checks_out = self
                .inputs
                .iter()
                .any(|input| matches!(input.addon, Some(AddonSource::Git(_))));

            return if checks_out {
                written_once(all, written_by_two_inputs)
            } else {
                Ok(all)
            };
        }

        let mut picked = Vec::new();
        for selection in selections {
            let selected = selected_files(&found, selection)?;

            if selected.is_empty() {
                return Err(ProviderError::NothingSelected {
                    path: selection.from.to_string(),
                });
            }

            picked.extend(written_once(selected, written_by_two_inputs)?);
        }

        written_once(picked, selected_twice)
    }
}

fn selected_twice(path: String) -> ProviderError {
    ProviderError::SelectedTwice { path }
}

fn written_by_two_inputs(path: String) -> ProviderError {
    ProviderError::WrittenByTwoInputs { path }
}

fn written_once(
    files: Vec<File>,
    twice: fn(String) -> ProviderError,
) -> Result<Vec<File>, ProviderError> {
    let mut destinations = HashSet::new();

    for file in &files {
        if !destinations.insert(&file.path) {
            return Err(twice(file.path.to_string()));
        }
    }

    Ok(files)
}

fn selected_files(
    files: &[RelativePath],
    selection: &PackageSelection,
) -> Result<Vec<File>, ProviderError> {
    let destination = selection.destination();
    if files.contains(&selection.from) {
        return Ok(vec![File::copied(selection.from.clone(), destination)]);
    }

    files
        .iter()
        .filter_map(|file| {
            let inside = file.as_path().strip_prefix(selection.from.as_path()).ok()?;
            Some((file, inside.to_string_lossy().into_owned()))
        })
        .map(|(file, inside)| {
            let path = destination.join(&RelativePath::parse(&inside)?);

            Ok(File::copied(file.clone(), path))
        })
        .collect()
}
