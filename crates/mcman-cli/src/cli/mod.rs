use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use clap::{Args, Parser, Subcommand};
use mcman_ops::context::AppContext;
use mcman_store::Store;
use miette::Result;

use crate::config::Config;

mod api;
mod build;
mod completions;
mod edit;
mod explain;
mod init;
mod lsp;
mod manifest;
mod stdout;
mod store;
mod update;

pub use api::ApiArgs;
pub use build::BuildArgs;
pub use completions::CompletionsArgs;
pub use edit::EditArgs;
pub use explain::ExplainArgs;
pub use init::InitArgs;
pub use lsp::LspArgs;
pub use store::StoreArgs;
pub use update::UpdateArgs;

/// Build Minecraft servers and modpacks from mcman.kdl
#[derive(Debug, Parser)]
#[command(name = "mcman", version)]
pub struct Cli {
    /// Where downloads, builds and the HTTP cache go
    #[arg(long, env = "MCMAN_STORE", global = true)]
    pub store: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Resolve, download and install targets, reusing mcman.lock
    Build(BuildArgs),
    /// Resolve entries again and update mcman.lock
    Update(UpdateArgs),
    /// Change a pack's entries in the terminal
    Edit(EditArgs),
    /// Print each target's entries
    Explain(ExplainArgs),
    /// Write a starter project or a launcher instance
    Init(InitArgs),
    /// Check and complete mcman.kdl for an editor, over stdio
    Lsp(LspArgs),
    /// Query a service's API and print its response
    Api(ApiArgs),
    /// Manage the store
    Store(StoreArgs),
    /// Print a shell completion script
    Completions(CompletionsArgs),
}

#[derive(Debug, Args)]
pub struct ManifestArgs {
    /// Path to mcman.kdl [default: the nearest one here or above]
    #[arg(short = 'f', long)]
    pub manifest: Option<PathBuf>,
}

async fn open_context(store: Option<&Path>) -> Result<AppContext> {
    let config = Config::load()?;
    let store = Store::open(config.store_path(store)?).await?;

    Ok(AppContext {
        credentials: config.credentials(),
        ..AppContext::new(Arc::new(store))
    })
}

impl Cli {
    pub async fn run(self) -> Result<()> {
        let Some(command) = self.command else {
            return edit::without_command(self.store.as_deref()).await;
        };

        match command {
            Command::Build(args) => args.run(self.store.as_deref()).await,
            Command::Update(args) => args.run(self.store.as_deref()).await,
            Command::Edit(args) => args.run(self.store.as_deref()).await,
            Command::Explain(args) => args.run().await,
            Command::Init(args) => args.run(self.store.as_deref()).await,
            Command::Lsp(args) => args.run(self.store.as_deref()).await,
            Command::Api(args) => args.run().await,
            Command::Store(args) => args.run(self.store.as_deref()).await,
            Command::Completions(args) => args.run(),
        }
    }
}
