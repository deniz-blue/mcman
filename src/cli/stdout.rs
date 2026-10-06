use std::io::{self, Write};

use miette::{IntoDiagnostic, Result};

pub fn print_stdout(text: &str) -> Result<()> {
    let mut stdout = io::stdout().lock();

    match stdout
        .write_all(text.as_bytes())
        .and_then(|()| stdout.flush())
    {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        result => result.into_diagnostic(),
    }
}
