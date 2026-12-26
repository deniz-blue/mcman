use std::path::{Path, PathBuf};

use clap::Args;
use mcman_ops::{
    convert::{convert, OutputFormat, PackSource},
    install::STATE_FILE_NAME,
};
use mcman_output::TaskReporter;
use miette::Result;

use crate::cli::open_context;

#[derive(Debug, Args)]
pub struct ConvertArgs {
    /// Path or URL of a mcman.kdl, packwiz, packweave, mrpack or CurseForge pack, or an old
    /// server.toml, or a folder holding one
    pub pack: String,

    /// What to write: x.mrpack, x.zip (CurseForge), folder/pack.toml, folder/modpack.json or
    /// folder/mcman.kdl
    pub output: PathBuf,
}

impl ConvertArgs {
    pub async fn run(self, store: Option<&Path>) -> Result<()> {
        OutputFormat::of_output(&self.output)?;
        let source = PackSource::parse(&self.pack)?;
        let ctx = open_context(store).await?;
        let converted = {
            let reporter = TaskReporter::open();

            convert(&ctx, &source, &self.output, &reporter).await?
        };

        println!("wrote {}", self.output.display());
        if let Some(gitignore) = converted.ignored_state_file_in {
            println!("added {STATE_FILE_NAME} to {}", gitignore.display());
        }
        for (heading, lines) in [
            ("variables filled in", converted.filled_in),
            ("not carried over", converted.not_carried),
        ] {
            if !lines.is_empty() {
                println!("{heading}:");
                for line in lines {
                    println!("  {line}");
                }
            }
        }

        Ok(())
    }
}
