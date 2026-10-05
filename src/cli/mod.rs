use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};
use miette::Result;

mod build;
mod explain;
mod init;
mod manifest;
mod update;

pub use build::BuildArgs;
pub use explain::ExplainArgs;
pub use init::InitArgs;
pub use update::UpdateArgs;

#[derive(Debug, Parser)]
#[command(name = "mcman", version)]
pub struct Cli {
    #[arg(long, env = "MCMAN_STORE", global = true)]
    pub store: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    Build(BuildArgs),
    Update(UpdateArgs),
    Explain(ExplainArgs),
    Init(InitArgs),
}

#[derive(Debug, Args)]
pub struct ManifestArgs {
    #[arg(short = 'f', long)]
    pub manifest: Option<PathBuf>,
}

impl Cli {
    pub async fn run(self) -> Result<()> {
        match self.command {
            Command::Build(args) => args.run(self.store.as_deref()).await,
            Command::Update(args) => args.run(self.store.as_deref()).await,
            Command::Explain(args) => args.run().await,
            Command::Init(args) => args.run().await,
        }
    }
}
