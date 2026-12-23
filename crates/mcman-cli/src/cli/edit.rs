use std::{
    io::{stdin, stdout, IsTerminal},
    path::{Path, PathBuf},
};

use clap::{Args, CommandFactory};
use mcman_ops::editing::{pack_at, PackFile};
use miette::{bail, Result};

use crate::cli::{open_context, Cli};

#[derive(Debug, Args)]
pub struct EditArgs {
    /// mcman.kdl, a packwiz pack.toml, or a folder holding one [default: here]
    pub path: Option<PathBuf>,
}

impl EditArgs {
    pub async fn run(self, store: Option<&Path>) -> Result<()> {
        let path = self.path.unwrap_or_else(|| PathBuf::from("."));
        let Some(file) = pack_at(&path) else {
            bail!("no mcman.kdl or pack.toml at `{}`", path.display());
        };

        edit(file, store).await
    }
}

async fn edit(file: PackFile, store: Option<&Path>) -> Result<()> {
    if !(stdin().is_terminal() && stdout().is_terminal()) {
        bail!("`mcman edit` needs a terminal");
    }
    let ctx = open_context(store).await?;

    let settings = dirs::config_dir().map(|folder| folder.join("mcman").join("tui.toml"));

    tokio::task::block_in_place(|| mcman_tui::run(ctx, file, settings))
}

pub async fn without_command(store: Option<&Path>) -> Result<()> {
    let interactive = stdin().is_terminal() && stdout().is_terminal();

    match pack_at(Path::new(".")).filter(|_| interactive) {
        Some(file) => edit(file, store).await,
        None => {
            let mut required = Cli::command()
                .subcommand_required(true)
                .arg_required_else_help(true);
            required.get_matches_mut();

            Ok(())
        }
    }
}
