use std::path::Path;

use clap::Args;
use mcman_lsp::McmanDialect;
use miette::{IntoDiagnostic, Result};

use crate::cli::open_context;

#[derive(Debug, Args)]
pub struct LspArgs {
    // Editors commonly add `--stdio` to a language server's command line.
    #[arg(long, hide = true)]
    pub stdio: bool,
}

impl LspArgs {
    pub async fn run(self, store: Option<&Path>) -> Result<()> {
        let context = open_context(store).await?;

        McmanDialect::new(context)
            .serve_stdio()
            .await
            .into_diagnostic()
    }
}
