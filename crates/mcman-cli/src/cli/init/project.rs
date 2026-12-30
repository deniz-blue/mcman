use std::path::PathBuf;

use clap::Args;
use mcman_io::fs::write_atomically;
use mcman_ops::install::installed::{ignore_state_file, STATE_FILE_NAME};
use miette::{Diagnostic, Result};
use thiserror::Error;

use crate::cli::manifest::MANIFEST_NAME;

const INIT_TEMPLATE: &str = r#"platform minecraft version="1.21.1"
platform paper

use papermc paper

dir plugins {
    use modrinth luckperms
}

target server path="./server" type=server
"#;

#[derive(Debug, Error, Diagnostic)]
#[error("`{}` already exists", .path.display())]
#[diagnostic(code(mcman::manifest_exists))]
struct ManifestExists {
    path: PathBuf,
}

#[derive(Debug, Args)]
pub struct InitProjectArgs {
    /// Folder or .kdl file to create the manifest in [default: .]
    pub path: Option<PathBuf>,
}

impl InitProjectArgs {
    pub async fn run(self) -> Result<()> {
        let path = manifest_path_for(self.path);

        if path.exists() {
            return Err(ManifestExists { path }.into());
        }

        write_atomically(&path, INIT_TEMPLATE.as_bytes()).await?;

        println!("wrote {}", path.display());

        let gitignore = path.with_file_name(".gitignore");
        if ignore_state_file(&gitignore).await? {
            println!("added {STATE_FILE_NAME} to {}", gitignore.display());
        }

        Ok(())
    }
}

fn manifest_path_for(argument: Option<PathBuf>) -> PathBuf {
    match argument {
        Some(file) if file.extension().is_some_and(|extension| extension == "kdl") => file,
        Some(folder) => folder.join(MANIFEST_NAME),
        None => PathBuf::from(MANIFEST_NAME),
    }
}
