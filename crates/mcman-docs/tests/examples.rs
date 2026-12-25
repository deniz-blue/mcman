use std::{fs, path::PathBuf};

use clap::{Command, CommandFactory, Parser as _};
use mcman_cli::cli::Cli;
use mcman_docs::{
    command_examples, docs_directory, every_example, example_of, page_files, reference_pages,
    words_of, ExampleUses,
};
use mcman_kdl::{KdlDocument, KdlNode, KdlRead};
use mcman_model::{flat, manifest::Manifest};
use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd};

#[test]
fn every_example_is_a_manifest_mcman_reads() {
    let examples = every_example(&docs_directory()).expect("examples can be read");
    assert!(!examples.is_empty());

    for example in examples {
        let name = example.file.display().to_string();
        let manifest = Manifest::parse_from_str(&name, &example.text)
            .unwrap_or_else(|error| panic!("{:?}", miette::Report::new(error)));
        flat::from_manifest(&manifest).unwrap_or_else(|error| panic!("{name}: {error}"));
    }
}

#[test]
fn every_page_has_an_example_of_what_it_documents() {
    for page in reference_pages() {
        let example = example_of(&docs_directory(), &page.key)
            .expect("examples can be read")
            .unwrap_or_else(|| panic!("docs/examples/{}.kdl is missing", page.key));
        let document: KdlDocument = example.text.parse().expect("an example is KDL");

        assert!(
            any_node(&document, &|node| is_use_of(node, &page.example_uses)),
            "docs/examples/{}.kdl does not use {:?}",
            page.key,
            page.example_uses
        );
    }
}

#[test]
fn every_example_belongs_to_a_page() {
    let docs = docs_directory();
    let shown: Vec<_> = reference_pages()
        .iter()
        .map(|page| docs.join(format!("examples/{}.kdl", page.key)))
        .collect();

    for example in every_example(&docs).expect("examples can be read") {
        assert!(
            shown.contains(&example.file),
            "{} is shown on no page",
            example.file.display()
        );
    }
}

#[test]
fn every_kdl_block_written_in_a_page_is_read_by_mcman() {
    for page in page_files(&docs_directory()).expect("pages can be listed") {
        let text = fs::read_to_string(&page).expect("a page can be read");

        for block in kdl_blocks(&text) {
            Manifest::parse_from_str(&page.display().to_string(), &block)
                .unwrap_or_else(|error| panic!("{:?}", miette::Report::new(error)));
        }
    }
}

#[test]
fn formatting_an_example_keeps_what_it_says() {
    let docs = docs_directory();
    let mut written: Vec<(PathBuf, String)> = every_example(&docs)
        .expect("examples can be read")
        .into_iter()
        .map(|example| (example.file, example.text))
        .collect();
    for page in page_files(&docs).expect("pages can be listed") {
        let text = fs::read_to_string(&page).expect("a page can be read");
        written.extend(
            kdl_blocks(&text)
                .into_iter()
                .map(|block| (page.clone(), block)),
        );
    }

    for (file, text) in written {
        let name = file.display().to_string();
        let manifest = |text: &str| {
            Manifest::parse_from_str(&name, text)
                .unwrap_or_else(|error| panic!("{:?}", miette::Report::new(error)))
        };
        let formatted = mcman_kdl::format(&text).unwrap_or_else(|error| panic!("{name}: {error}"));

        assert_eq!(manifest(&formatted), manifest(&text), "{name}");
        assert_eq!(
            mcman_kdl::format(&formatted).expect("still KDL"),
            formatted,
            "{name}"
        );
    }
}

fn kdl_blocks(markdown: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut open: Option<String> = None;

    for event in Parser::new(markdown) {
        match event {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(language))) => {
                open = (language.as_ref() == "kdl").then(String::new);
            }
            Event::Text(text) => {
                if let Some(block) = &mut open {
                    block.push_str(&text);
                }
            }
            Event::End(TagEnd::CodeBlock) => blocks.extend(open.take()),
            _ => {}
        }
    }

    blocks
}

#[test]
fn every_command_example_is_a_command_mcman_reads() {
    let examples = command_examples(&docs_directory()).expect("examples can be read");
    assert!(!examples.is_empty());

    for line in examples {
        Cli::try_parse_from(words_of(&line)).unwrap_or_else(|error| panic!("{line}\n{error}"));
    }
}

#[test]
fn every_api_command_has_an_example() {
    let examples = command_examples(&docs_directory()).expect("examples can be read");
    let cli = Cli::command();
    let api = cli.find_subcommand("api").expect("mcman has `api`");

    for path in leaf_paths(api, vec!["mcman", "api"]) {
        assert!(
            examples
                .iter()
                .any(|line| words_of(line).starts_with(&path)),
            "no example in docs/examples/commands runs `{}`",
            path.join(" ")
        );
    }
}

fn leaf_paths<'a>(command: &'a Command, path: Vec<&'a str>) -> Vec<Vec<&'a str>> {
    let inner: Vec<Vec<&str>> = command
        .get_subcommands()
        .flat_map(|inner| leaf_paths(inner, [path.clone(), vec![inner.get_name()]].concat()))
        .collect();

    match inner.is_empty() {
        true => vec![path],
        false => inner,
    }
}

fn is_use_of(node: &KdlNode, wanted: &ExampleUses) -> bool {
    let name = node.name().value();
    let argument = |index: usize| node.get(index).and_then(|value| value.as_string());

    match wanted {
        ExampleUses::Node(wanted) => name == *wanted,
        ExampleUses::TypedNode { node, type_name } => {
            name == *node && argument(0) == Some(type_name)
        }
        ExampleUses::TargetType(wanted) => {
            let written = node.get("type").and_then(|value| value.as_string());
            name == "target" && written == Some(wanted)
        }
    }
}

fn any_node(document: &KdlDocument, matches: &dyn Fn(&KdlNode) -> bool) -> bool {
    document.nodes().iter().any(|node| {
        matches(node)
            || node
                .children()
                .is_some_and(|children| any_node(children, matches))
    })
}
