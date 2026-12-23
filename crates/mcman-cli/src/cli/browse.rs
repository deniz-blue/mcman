use std::{
    io::{stdin, stdout, IsTerminal},
    path::{Path, PathBuf},
};

use clap::Args;
use mcman_tui::Browsing;
use miette::{bail, Result};

use crate::cli::{open_context, settings_file};

#[derive(Debug, Args)]
pub struct BrowseArgs {
    /// Search text, `modrinth/create` or a project URL
    pub query: Option<String>,

    /// Restrict to a Minecraft version
    #[arg(long = "version", value_name = "VERSION")]
    pub minecraft: Option<String>,

    /// Restrict to a platform, such as fabric or paper
    #[arg(long)]
    pub loader: Option<String>,
}

impl BrowseArgs {
    pub async fn run(self, store: Option<&Path>) -> Result<()> {
        if !(stdin().is_terminal() && stdout().is_terminal()) {
            bail!("`mcman browse` needs a terminal");
        }
        let ctx = open_context(store).await?;
        let browsing = Browsing {
            folder: PathBuf::from("."),
            minecraft: self.minecraft,
            loader: self.loader.map(|loader| loader.to_lowercase()),
            saved: Vec::new(),
        };
        let query = self.query.unwrap_or_default();

        let saved = tokio::task::block_in_place(|| {
            mcman_tui::browse(ctx, browsing, &query, settings_file())
        })?;
        for file in saved {
            println!("saved {}", file.display());
        }

        Ok(())
    }
}
