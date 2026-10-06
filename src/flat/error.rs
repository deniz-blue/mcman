use miette::{Diagnostic, SourceSpan};
use thiserror::Error;

use crate::core::relative_path::RelativePath;

#[derive(Debug, Error, Diagnostic)]
pub enum FlattenError {
    #[error("package `{name}` is declared again in {}", describe(.group))]
    #[diagnostic(
        code(mcman::redeclared_package),
        help("A package may be declared once on the path from the root to a target.")
    )]
    RedeclaredPackage {
        name: String,
        group: Option<String>,
        #[label("declared again here")]
        at: SourceSpan,
    },

    #[error("`{destination}` is written by more than one `fs:copy` or `fs:symlink` in {}", describe(.group))]
    #[diagnostic(
        code(mcman::conflicting_file),
        help("Two declarations on the same path would race to write the same file.")
    )]
    ConflictingFile {
        destination: RelativePath,
        group: Option<String>,
        #[label("also written here")]
        at: SourceSpan,
    },

    #[error("a second platform `{name}` is declared in {}", describe(.group))]
    #[diagnostic(
        code(mcman::redeclared_platform),
        help("A target declares each platform once. To give some targets a different one, move it into a group that only those targets are under.")
    )]
    RedeclaredPlatform {
        name: String,
        group: Option<String>,
        #[label("declared again here")]
        at: SourceSpan,
        #[label("already declared here")]
        first: SourceSpan,
    },

    #[error("platform `{name}` needs a `{required}` platform")]
    #[diagnostic(
        code(mcman::missing_platform),
        help("Declare `platform {required}` in this group or one above it.")
    )]
    MissingPlatform {
        name: String,
        required: String,
        #[label("declared here")]
        at: SourceSpan,
    },

    #[error("target `{name}` is declared more than once")]
    #[diagnostic(
        code(mcman::duplicate_target),
        help("Target names key the lockfile, so each must name exactly one output.")
    )]
    DuplicateTarget {
        name: String,
        #[label("declared again here")]
        at: SourceSpan,
    },
}

fn describe(group: &Option<String>) -> String {
    match group {
        Some(label) => format!("group `{label}`"),
        None => String::from("the manifest root"),
    }
}
