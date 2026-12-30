use mcman_model::{
    flat,
    manifest::{Manifest, ReadManifest},
};
use miette::Diagnostic;

#[derive(Clone, Debug)]
pub struct KdlProblem {
    pub at: usize,
    pub message: String,
}

pub fn of(read: &ReadManifest) -> Vec<KdlProblem> {
    let written = read.errors.iter().map(|error| KdlProblem {
        at: error.at.offset(),
        message: error.message.clone(),
    });
    let (_, combined) = flat::from_manifest_collecting(&read.manifest);
    let combined = combined.into_iter().map(|error| KdlProblem {
        at: error
            .labels()
            .and_then(|mut labels| labels.next())
            .map_or(0, |label| label.offset()),
        message: error.to_string(),
    });

    written.chain(combined).collect()
}

pub fn in_text(text: &str) -> Vec<crate::LineProblem> {
    of(&Manifest::read_text(text))
        .into_iter()
        .map(|problem| {
            let before = &text[..text.floor_char_boundary(problem.at)];

            crate::LineProblem {
                line: before.matches('\n').count() + 1,
                message: problem.message,
            }
        })
        .collect()
}
