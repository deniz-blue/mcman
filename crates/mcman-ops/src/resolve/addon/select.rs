use glob::Pattern;

use crate::resolve::ProviderError;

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
