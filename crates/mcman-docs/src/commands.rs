use clap::{Arg, ArgAction, Command, CommandFactory};
use mcman_cli::cli::Cli;

use crate::{
    examples::words_of,
    markdown::{code, fenced, prose, table},
};

const HELP: &str = "help";

#[derive(Debug)]
pub struct CommandPage {
    pub name: String,
    text: String,
}

impl CommandPage {
    pub fn file_stem(&self) -> String {
        format!("commands/{}", self.name)
    }

    pub fn to_markdown(&self, marker: &str) -> String {
        format!("{marker}\n\n{}", self.text)
    }
}

#[derive(Debug)]
struct Leaf<'a> {
    path: Vec<&'a str>,
    command: &'a Command,
}

impl Leaf<'_> {
    fn shows(&self, command_line: &str) -> bool {
        words_of(command_line).starts_with(&self.path)
    }
}

pub fn command_pages(examples: &[String]) -> Vec<CommandPage> {
    let mut cli = Cli::command();
    cli.build();

    cli.get_subcommands()
        .filter(|command| command.get_name() != HELP)
        .map(|command| CommandPage {
            name: command.get_name().to_owned(),
            text: page_text(command, &[cli.get_name(), command.get_name()], examples),
        })
        .collect()
}

fn page_text(command: &Command, path: &[&str], examples: &[String]) -> String {
    let leaves = leaves(command, path);
    let title = format!("# `{}`\n\n{}\n", path.join(" "), about(command));

    match leaves.as_slice() {
        [only] if only.path == path => format!("{title}\n{}", usage(only, examples)),
        _ => {
            let sections: Vec<String> = leaves.iter().map(|leaf| section(leaf, examples)).collect();
            format!("{title}\n{}", sections.join("\n"))
        }
    }
}

fn leaves<'a>(command: &'a Command, path: &[&'a str]) -> Vec<Leaf<'a>> {
    let inner: Vec<Leaf> = command
        .get_subcommands()
        .filter(|inner| inner.get_name() != HELP)
        .flat_map(|inner| leaves(inner, &[path, &[inner.get_name()]].concat()))
        .collect();

    match inner.is_empty() {
        true => vec![Leaf {
            path: path.to_vec(),
            command,
        }],
        false => inner,
    }
}

fn about(command: &Command) -> String {
    command
        .get_long_about()
        .or_else(|| command.get_about())
        .map(|about| prose(&about.to_string()))
        .unwrap_or_default()
}

fn section(leaf: &Leaf, examples: &[String]) -> String {
    format!(
        "## `{}`\n\n{}\n\n{}",
        leaf.path.join(" "),
        about(leaf.command),
        usage(leaf, examples)
    )
}

fn usage(leaf: &Leaf, examples: &[String]) -> String {
    let shown: Vec<&str> = examples
        .iter()
        .filter(|line| leaf.shows(line))
        .map(String::as_str)
        .collect();
    let parts = [
        (!shown.is_empty()).then(|| fenced("sh", &shown.join("\n"))),
        Some(options_of(leaf.command)).filter(|options| !options.is_empty()),
    ];

    parts.into_iter().flatten().collect::<Vec<_>>().join("\n")
}

fn options_of(command: &Command) -> String {
    let options: Vec<&Arg> = command
        .get_arguments()
        .filter(|argument| {
            !matches!(
                argument.get_action(),
                ArgAction::Help | ArgAction::HelpShort | ArgAction::HelpLong | ArgAction::Version
            ) && !argument.is_hide_set()
                && !argument.is_global_set()
        })
        .collect();

    if options.is_empty() {
        return String::new();
    }

    let rows = options
        .iter()
        .map(|argument| vec![code(&written_as(argument)), explanation(argument)]);

    table(&["Option", "Description"], rows)
}

fn written_as(argument: &Arg) -> String {
    let value: String = argument
        .get_value_names()
        .unwrap_or_default()
        .iter()
        .map(|name| format!("<{name}>"))
        .collect::<Vec<_>>()
        .join(" ");

    if argument.is_positional() {
        return value;
    }

    let flags: Vec<String> = argument
        .get_short()
        .map(|short| format!("-{short}"))
        .into_iter()
        .chain(argument.get_long().map(|long| format!("--{long}")))
        .collect();

    match argument.get_action().takes_values() {
        true => format!("{} {value}", flags.join(", ")),
        false => flags.join(", "),
    }
}

fn explanation(argument: &Arg) -> String {
    let help = argument
        .get_help()
        .map(|help| help.to_string())
        .unwrap_or_default();
    let mut text = prose(&help);

    if !argument.get_action().takes_values() {
        return text;
    }

    let defaults: Vec<String> = argument
        .get_default_values()
        .iter()
        .map(|value| code(&value.to_string_lossy()))
        .collect();
    if !defaults.is_empty() {
        text.push_str(&format!(" [default: {}]", defaults.join(", ")));
    }

    if argument.is_hide_possible_values_set() {
        return text;
    }

    let choices: Vec<String> = argument
        .get_possible_values()
        .iter()
        .map(|value| code(value.get_name()))
        .collect();
    if !choices.is_empty() {
        text.push_str(&format!(" ({})", choices.join(", ")));
    }

    text
}

#[cfg(test)]
mod tests {
    use clap::{Arg, Command};

    use super::options_of;

    #[test]
    fn an_argument_called_version_is_listed() {
        let command = Command::new("builds").arg(Arg::new("version").value_name("VERSION"));

        assert!(options_of(&command).contains("<VERSION>"));
    }
}
