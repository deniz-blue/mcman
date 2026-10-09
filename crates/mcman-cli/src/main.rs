use clap::Parser;
use miette::Result;

mod cli;
mod config;

use crate::cli::Cli;

#[tokio::main]
async fn main() -> Result<()> {
    Cli::parse().run().await
}
