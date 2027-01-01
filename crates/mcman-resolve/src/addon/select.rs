use glob::Pattern;
use mcman_model::{platform::Platform, project_kind::ProjectKind};

use crate::{addon::ResolveContext, error::ProviderError};

impl ResolveContext<'_> {
    pub fn select_build<'a, T>(
        &self,
        files: &'a [T],
        name_of: impl Fn(&T) -> &str,
        requested: Option<&str>,
        property: &'static str,
    ) -> Result<&'a T, ProviderError> {
        let loaders = Platform::loaders(self.platforms);
        let served: Vec<ProjectKind> = loaders
            .iter()
            .filter_map(|loader| ProjectKind::of_loader(loader))
            .collect();
        let fitting: Vec<&T> = files
            .iter()
            .filter(|file| !is_jar_for_another_kind(name_of(file), &served))
            .collect();

        if fitting.is_empty() && requested.is_none() {
            if let Some(file) = files.first() {
                return Err(ProviderError::NoBuildForPlatforms {
                    file: name_of(file).to_owned(),
                    property,
                });
            }
        }

        match select_by_name(&fitting, |file| name_of(file), requested, property) {
            Ok(file) => Ok(file),
            Err(_) if requested.is_some() => select_by_name(files, name_of, requested, property),
            Err(error) => Err(error),
        }
    }
}

fn is_jar_for_another_kind(file: &str, served: &[ProjectKind]) -> bool {
    let Some(name) = file.strip_suffix(".jar") else {
        return false;
    };
    let named: Vec<ProjectKind> = name
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter_map(|word| ProjectKind::of_loader(&word.to_ascii_lowercase()))
        .collect();

    !served.is_empty() && !named.is_empty() && !named.iter().any(|kind| served.contains(kind))
}

pub fn select_by_name<'a, T>(
    files: &'a [T],
    name_of: impl Fn(&T) -> &str,
    requested: Option<&str>,
    property: &'static str,
) -> Result<&'a T, ProviderError> {
    let pattern = requested
        .map(|requested| {
            Pattern::new(requested).map_err(|source| ProviderError::InvalidPattern {
                pattern: requested.to_owned(),
                source,
            })
        })
        .transpose()?;

    let matching: Vec<&T> = files
        .iter()
        .filter(|file| {
            pattern
                .as_ref()
                .is_none_or(|pattern| pattern.matches(name_of(file)))
        })
        .collect();

    match matching.as_slice() {
        [file] => Ok(file),
        [] => Err(ProviderError::NoSuchFile {
            file: requested.unwrap_or("*").to_owned(),
        }),
        several => Err(ProviderError::AmbiguousFile {
            files: several
                .iter()
                .map(|file| name_of(file))
                .collect::<Vec<_>>()
                .join(", "),
            property,
        }),
    }
}
