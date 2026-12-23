use clap::{Args, CommandFactory};
use clap_complete::{generate, Shell};
use miette::{IntoDiagnostic, Result};

use crate::cli::{stdout::print_stdout, Cli};

#[derive(Debug, Args)]
pub struct CompletionsArgs {
    /// Shell: `bash`, `elvish`, `fish`, `powershell` or `zsh`
    #[arg(hide_possible_values = true)]
    pub shell: Shell,
}

impl CompletionsArgs {
    pub fn run(&self) -> Result<()> {
        let mut command = Cli::command();
        let name = command.get_name().to_owned();
        let mut script = Vec::new();
        generate(self.shell, &mut command, name, &mut script);

        print_stdout(&String::from_utf8(script).into_diagnostic()?)
    }
}
