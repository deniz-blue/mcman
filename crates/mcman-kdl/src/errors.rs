use miette::{Diagnostic, NamedSource, SourceSpan};
use thiserror::Error;

#[derive(Clone, Debug, Error, Diagnostic)]
#[error("{message}")]
pub struct DecodeError {
    pub message: String,
    #[label]
    pub at: SourceSpan,
}

#[derive(Debug, Error, Diagnostic)]
#[error("could not read {}", .text.name())]
pub struct DecodeErrors {
    #[source_code]
    pub text: NamedSource<String>,
    #[related]
    pub errors: Vec<DecodeError>,
}

#[derive(Debug, Error, Diagnostic)]
pub enum KdlParseError {
    #[error(transparent)]
    #[diagnostic(transparent)]
    Syntax(#[from] kdl::KdlError),

    #[error(transparent)]
    #[diagnostic(transparent)]
    Decode(#[from] DecodeErrors),
}

#[derive(Default)]
pub struct Errors(Vec<DecodeError>);

impl Errors {
    pub fn push(&mut self, at: SourceSpan, message: impl Into<String>) {
        self.0.push(DecodeError {
            message: message.into(),
            at,
        });
    }

    pub fn into_vec(self) -> Vec<DecodeError> {
        self.0
    }

    pub fn into_report(self, name: &str, text: &str) -> Option<DecodeErrors> {
        if self.0.is_empty() {
            return None;
        }

        Some(DecodeErrors {
            text: NamedSource::new(name, text.to_owned()).with_language("kdl"),
            errors: self.0,
        })
    }
}
