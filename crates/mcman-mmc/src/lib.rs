mod config;
mod error;
mod instance;
mod launcher;
mod process;

pub use error::MmcError;
pub use instance::{Instance, Loader, LoaderVersion, NewInstance, Patch};
pub use launcher::{Launcher, LauncherKind, LauncherPlaces};
pub use process::{GameProcess, Stopped};
