use std::path::Path;

use clap::{Args, Subcommand};
use mcman_store::Store;
use miette::Result;

use crate::config::Config;

#[derive(Debug, Args)]
pub struct StoreArgs {
    #[command(subcommand)]
    pub command: StoreCommand,
}

#[derive(Debug, Subcommand)]
pub enum StoreCommand {
    /// Delete every download, build, log and cached response
    Clear,
}

impl StoreArgs {
    pub async fn run(self, store: Option<&Path>) -> Result<()> {
        let path = Config::load()?.store_path(store)?;

        match self.command {
            StoreCommand::Clear => {
                Store::clear(&path).await?;
                println!("cleared {}", path.display());
            }
        }

        Ok(())
    }
}
