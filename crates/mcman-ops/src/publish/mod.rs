mod destination;
mod ftp;
mod record;
mod remote;
mod ssh;
mod upload;

pub use destination::{Destination, DestinationError, FtpDestination, SshDestination};
pub use upload::{PasswordPrompt, Server, Upload};
