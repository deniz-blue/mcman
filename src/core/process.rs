use std::{ffi::OsStr, process::Stdio};

use tokio::process::Command;

pub fn noninteractive_command(program: impl AsRef<OsStr>) -> Command {
    let mut command = Command::new(program);

    // git asks for credentials on /dev/tty, so a null stdin alone does not stop the prompt.
    command
        .stdin(Stdio::null())
        .env("GIT_TERMINAL_PROMPT", "0")
        .kill_on_drop(true);

    command
}
