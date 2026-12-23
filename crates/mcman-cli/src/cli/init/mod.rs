use std::path::Path;

use clap::{Args, Subcommand};
use miette::Result;

mod mmc;
mod project;

use mmc::InitMmcArgs;
use project::InitProjectArgs;

#[derive(Debug, Args)]
pub struct InitArgs {
    #[command(subcommand)]
    command: InitCommand,
}

#[derive(Debug, Subcommand)]
enum InitCommand {
    /// Start a new mcman.kdl
    Project(InitProjectArgs),
    /// Make a MultiMC or Prism Launcher instance
    Mmc(InitMmcArgs),
}

impl InitArgs {
    pub async fn run(self, store: Option<&Path>) -> Result<()> {
        match self.command {
            InitCommand::Project(args) => args.run(store).await,
            InitCommand::Mmc(args) => args.run().await,
        }
    }
}
