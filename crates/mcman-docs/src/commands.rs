use clap::{Arg, Command, CommandFactory};
use mcman_cli::cli::Cli;

use crate::{
    examples::words_of,
    markdown::{code, fenced, prose, table},
};

const ON_ONE_PAGE: &str = "api";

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

pub fn fragments(examples: &[String]) -> Vec<(String, String)> {
    let mut cli = Cli::command();
    cli.build();

    let (together, apart): (Vec<Leaf>, Vec<Leaf>) = leaves(&cli, &[cli.get_name()])
        .into_iter()
        .partition(|leaf| leaf.path[1] == ON_ONE_PAGE);
    let one_page: Vec<String> = together
        .iter()
        .map(|leaf| section(leaf, examples))
        .collect();

    apart
        .iter()
        .map(|leaf| (leaf.path[1..].join("-"), options_of(leaf.command)))
        .filter(|(_, text)| !text.is_empty())
        .chain([(ON_ONE_PAGE.to_owned(), one_page.join("\n"))])
        .collect()
}

fn leaves<'a>(command: &'a Command, path: &[&'a str]) -> Vec<Leaf<'a>> {
    let inner: Vec<Leaf> = command
        .get_subcommands()
        .filter(|inner| inner.get_name() != "help")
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

fn section(leaf: &Leaf, examples: &[String]) -> String {
    let about = leaf
        .command
        .get_about()
        .map(|about| about.to_string())
        .unwrap_or_default();
    let shown: Vec<&str> = examples
        .iter()
        .filter(|line| leaf.shows(line))
        .map(String::as_str)
        .collect();
    let mut text = format!("## `{}`\n\n{}\n\n", leaf.path.join(" "), prose(&about));

    if !shown.is_empty() {
        text.push_str(&fenced("sh", &shown.join("\n")));
        text.push('\n');
    }
    text.push_str(&options_of(leaf.command));

    text
}

fn options_of(command: &Command) -> String {
    let options: Vec<&Arg> = command
        .get_arguments()
        .filter(|argument| {
            !matches!(argument.get_id().as_str(), "help" | "version")
                && !argument.is_hide_set()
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
