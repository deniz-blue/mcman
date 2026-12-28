use glob::Pattern;
use mcman_model::project_kind::ProjectKind;

use crate::resolve::{addon::ResolveContext, ProviderError};

impl ResolveContext<'_> {
    pub fn select_build<'a, T>(
        &self,
        files: &'a [T],
        name_of: impl Fn(&T) -> &str,
        requested: Option<&str>,
        property: &'static str,
    ) -> Result<&'a T, ProviderError> {
        let Some(kind) = self.mod_or_plugin_folder() else {
            return select_by_name(files, name_of, requested, property);
        };
        let fitting: Vec<&T> = files
            .iter()
            .filter(|file| !is_named_for_another_kind(name_of(file), kind))
            .collect();

        if fitting.is_empty() && requested.is_none() {
            if let Some(file) = files.first() {
                let way_out = match property {
                    "asset" => "Name one with `asset=` to take it anyway.",
                    _ => "Name one with `artifact=` to take it anyway.",
                };

                return Err(self.no_build(kind, name_of(file), way_out));
            }
        }

        match select_by_name(&fitting, |file| name_of(file), requested, property) {
            Ok(file) => Ok(file),
            Err(_) if requested.is_some() => select_by_name(files, name_of, requested, property),
            Err(error) => Err(error),
        }
    }
}

fn is_named_for_another_kind(file: &str, kind: ProjectKind) -> bool {
    let named: Vec<ProjectKind> = file
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter_map(|word| ProjectKind::of_loader(&word.to_ascii_lowercase()))
        .collect();

    !named.is_empty() && !named.contains(&kind)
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
