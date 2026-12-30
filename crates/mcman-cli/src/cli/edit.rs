use std::{
    io::{stdin, stdout, IsTerminal},
    path::{Path, PathBuf},
};

use clap::Args;
use mcman_ops::convert::pack_file::{pack_at, PACKS_THAT_OPEN};
use miette::{bail, Result};

use crate::cli::{open_context, settings_file};

#[derive(Debug, Args)]
pub struct EditArgs {
    /// A mcman.kdl, packwiz pack.toml, packweave modpack.json, mrpack, CurseForge zip, a folder
    /// holding one, or a Prism or MultiMC instance [default: current folder]
    pub path: Option<PathBuf>,
}

impl EditArgs {
    pub async fn run(self, store: Option<&Path>) -> Result<()> {
        let path = self.path.unwrap_or_else(|| PathBuf::from("."));
        let Some(file) = pack_at(&path) else {
            bail!(
                "no pack at `{}`: `mcman edit` opens {PACKS_THAT_OPEN}",
                path.display()
            );
        };

        if !(stdin().is_terminal() && stdout().is_terminal()) {
            bail!("`mcman edit` needs a terminal");
        }
        let ctx = open_context(store).await?;

        tokio::task::block_in_place(|| mcman_tui::run(ctx, file, settings_file()))
    }
}
