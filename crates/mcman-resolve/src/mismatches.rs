use miette::{Diagnostic, LabeledSpan, Report, Result};
use thiserror::Error;

use crate::{broken::with_causes, error::ResolveError};

#[derive(Debug, Error, Diagnostic)]
#[error("the lockfile does not match the manifest, and `--locked` was given:{list}")]
#[diagnostic(
    code(mcman::not_locked),
    help("Run `mcman update` to lock it, or build without `--locked`.")
)]
struct OutdatedLockfile {
    list: String,
    #[label(collection)]
    declarations: Vec<LabeledSpan>,
}

#[derive(Default)]
pub(super) struct Mismatches {
    declared: Vec<ResolveError>,
}

impl Mismatches {
    pub fn declare(&mut self, error: ResolveError) {
        let is_declared = self
            .declared
            .iter()
            .any(|held| declaration(held) == declaration(&error));

        if !is_declared {
            self.declared.push(error);
        }
    }

    pub fn into_result(mut self) -> Result<()> {
        match self.declared.len() {
            0 => return Ok(()),
            1 => return Err(self.declared.remove(0).into()),
            _ => {}
        }

        let mut list = String::new();
        let mut declarations = Vec::new();

        for error in self.declared {
            let (label, at) = declaration(&error);
            declarations.push(LabeledSpan::new_with_span(None, at));
            list.push_str(&format!("\n- `{label}`"));
            if let ResolveError::Provider { source, .. } = error {
                list.push_str(&format!(": {}", with_causes(&Report::new(source))));
            }
        }

        Err(OutdatedLockfile { list, declarations }.into())
    }
}

fn declaration(error: &ResolveError) -> (&str, miette::SourceSpan) {
    match error {
        ResolveError::Provider {
            declaration, at, ..
        }
        | ResolveError::NotLocked { declaration, at } => (declaration, *at),
    }
}
