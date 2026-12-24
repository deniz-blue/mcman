use std::{io, path::PathBuf};

use mcman_io::fs::FsError;
use miette::Diagnostic;
use thiserror::Error;

#[derive(Debug, Error, Diagnostic)]
pub enum MmcError {
    #[error("`{}` is already an instance", .folder.display())]
    #[diagnostic(code(mcman::instance_exists))]
    InstanceExists { folder: PathBuf },

    #[error("`{}` has no `instance.cfg`, so it is not an instance", .folder.display())]
    #[diagnostic(code(mcman::not_an_instance))]
    NotAnInstance { folder: PathBuf },

    #[error("could not read `{}`", .path.display())]
    #[diagnostic(code(mcman::launcher_config))]
    Config {
        path: PathBuf,
        #[source]
        source: ini::Error,
    },

    #[error("could not find the program that starts Prism Launcher")]
    #[diagnostic(code(mcman::no_launcher), help("put `prismlauncher` on your PATH"))]
    NoProgram,

    #[error("could not start Prism Launcher")]
    #[diagnostic(code(mcman::launch))]
    Launch(#[source] io::Error),

    #[error("could not look at the running programs")]
    #[diagnostic(code(mcman::processes))]
    Processes(#[source] sysinfo::Error),

    #[error("could not stop the game, process {pid}")]
    #[diagnostic(code(mcman::stop_game))]
    Stop { pid: u32 },

    #[error(transparent)]
    #[diagnostic(transparent)]
    Fs(#[from] FsError),
}
