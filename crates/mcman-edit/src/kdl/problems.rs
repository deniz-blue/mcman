use mcman_kdl::DecodeError;
use mcman_model::{flat, manifest::ReadManifest};
use miette::Diagnostic;

pub fn of(read: &ReadManifest) -> Vec<DecodeError> {
    let (_, combined) = flat::from_manifest_collecting(&read.manifest);
    let combined = combined.into_iter().map(|error| {
        let label = error.labels().and_then(|mut labels| labels.next());

        DecodeError {
            at: (label.map_or(0, |label| label.offset()), 0).into(),
            message: error.to_string(),
        }
    });

    read.errors.iter().cloned().chain(combined).collect()
}
