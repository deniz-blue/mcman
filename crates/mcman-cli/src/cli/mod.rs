use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use clap::{Args, CommandFactory, Parser, Subcommand};
use mcman_resolve::context::AppContext;
use mcman_store::Store;
use miette::{IntoDiagnostic, Result};

use crate::config::Config;

mod api;
mod browse;
mod build;
mod check;
mod completions;
mod convert;
mod diff;
mod edit;
mod explain;
mod fmt;
mod init;
mod lsp;
mod manifest;
mod publish;
mod pull;
mod stdout;
mod store;
mod update;

pub use api::ApiArgs;
pub use browse::BrowseArgs;
pub use build::BuildArgs;
pub use check::CheckArgs;
pub use completions::CompletionsArgs;
pub use convert::ConvertArgs;
pub use diff::DiffArgs;
pub use edit::EditArgs;
pub use explain::ExplainArgs;
pub use fmt::FmtArgs;
pub use init::InitArgs;
pub use lsp::LspArgs;
pub use publish::PublishArgs;
pub use pull::PullArgs;
pub use store::StoreArgs;
pub use update::UpdateArgs;

/// Build Minecraft servers and modpacks from mcman.kdl
#[derive(Debug, Parser)]
#[command(name = "mcman", version)]
pub struct Cli {
    /// Folder for downloads
    #[arg(long, env = "MCMAN_STORE", global = true)]
    pub store: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Build your server or pack
    Build(BuildArgs),
    /// Build a target and upload it
    ///
    /// A target's files can go to a folder on a server, over ssh or FTP. mcman keeps a list of the files it published in `.mcman.state.json` on the server, and a file that was already there and is identical to the built one goes on it too. A listed file nobody edited there is replaced or removed as the pack changes. An edited file is never removed. It and any other file in the way are asked about before they are replaced, and `--yes` leaves them. `meta:overwrite=#true` replaces without asking once the target has been published there, and `meta:overwrite=#false` leaves an edited file without asking. Nothing else there, such as the world, is touched.
    ///
    /// Over FTP mcman takes the password from `FTP_PASSWORD`, or `ftp_password` in the config file, and asks for it when neither is set, which needs a terminal. Plain FTP sends the password and the files unencrypted. mcman uses TLS when the server offers it and says so when it does not, and `ftps://` refuses to go on without it.
    ///
    /// An `mrpack` target can be released as a new version of a Modrinth project, with `modrinth:` and the last part of the project's address. The version is the target's `meta version=`, and mcman stops if Modrinth already has it. The changelog is what `mcman diff --markdown` gives since the last git tag that had another version, or the file given with `--changelog`. `--channel` marks it as a beta or alpha. It needs a token with "Create versions" in `MODRINTH_TOKEN`, or `modrinth_token` in the config file.
    ///
    /// A `curseforge` target goes to a CurseForge project the same way, as `curseforge:` and the project's number. Uploading needs an upload token in `CURSEFORGE_UPLOAD_TOKEN`, or `curseforge_upload_token` in the config file, and the API key, which mcman uses to see what the project already has.
    ///
    /// An `mrpack` or `curseforge` target can also go to a GitHub release, as `github:owner/repository`, with `GITHUB_TOKEN` or `github_token`. The release is tagged with the version, and GitHub makes the tag on the default branch if the repository does not have it. mcman writes the release as a draft and publishes it once the file is in. A release that is already there gets the file added and keeps its notes, unless it has a file of that name, and a draft is published.
    Publish(PublishArgs),
    /// Get newer versions
    Update(UpdateArgs),
    /// Bring changes made in a built folder back into the project
    Pull(PullArgs),
    /// Write a pack out in another format
    Convert(ConvertArgs),
    /// Add and change mods in the terminal
    Edit(EditArgs),
    /// Search for mods and download them, without a pack
    Browse(BrowseArgs),
    /// Show what goes into each target
    Explain(ExplainArgs),
    /// Find what would crash or be missing
    Check(CheckArgs),
    /// Show what changed in the pack
    Diff(DiffArgs),
    /// Start a new project or launcher instance
    Init(InitArgs),
    /// Format mcman.kdl
    Fmt(FmtArgs),
    /// Check and complete mcman.kdl in an editor
    Lsp(LspArgs),
    /// Ask Modrinth, Mojang and others, and print the answer
    Api(ApiArgs),
    /// Manage downloads
    Store(StoreArgs),
    /// Print a shell completion script
    Completions(CompletionsArgs),
}

#[derive(Debug, Args)]
pub struct ManifestArgs {
    /// Manifest path [default: nearest in this folder or its parents]
    #[arg(short = 'f', long)]
    pub manifest: Option<PathBuf>,
}

fn settings_file() -> Option<PathBuf> {
    dirs::config_dir().map(|folder| folder.join("mcman").join("tui.toml"))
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
            Cli::command().print_help().into_diagnostic()?;
            std::process::exit(2);
        };

        match command {
            Command::Build(args) => args.run(self.store.as_deref()).await,
            Command::Publish(args) => args.run(self.store.as_deref()).await,
            Command::Update(args) => args.run(self.store.as_deref()).await,
            Command::Pull(args) => args.run(self.store.as_deref()).await,
            Command::Convert(args) => args.run(self.store.as_deref()).await,
            Command::Edit(args) => args.run(self.store.as_deref()).await,
            Command::Browse(args) => args.run(self.store.as_deref()).await,
            Command::Explain(args) => args.run().await,
            Command::Check(args) => args.run(self.store.as_deref()).await,
            Command::Diff(args) => args.run().await,
            Command::Init(args) => args.run().await,
            Command::Fmt(args) => args.run().await,
            Command::Lsp(args) => args.run(self.store.as_deref()).await,
            Command::Api(args) => args.run().await,
            Command::Store(args) => args.run(self.store.as_deref()).await,
            Command::Completions(args) => args.run(),
        }
    }
}
