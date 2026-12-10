use mcman_io::relative_path::{RelativePath, RelativePathError};
use miette::Diagnostic;
use thiserror::Error;

#[derive(Debug, Error, Diagnostic)]
pub enum PackweaveError {
    #[error(transparent)]
    #[diagnostic(transparent)]
    Path(#[from] RelativePathError),

    #[error("could not write `{path}`")]
    #[diagnostic(code(mcman::packweave_write))]
    Serialize {
        path: RelativePath,
        #[source]
        source: serde_json::Error,
    },
}
