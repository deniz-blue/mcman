use std::{io, path::Path};

use mcman_kdl::{DescribedEntry, NodeDescription};
use mcman_model::manifest::Manifest;

use crate::{
    examples::example_of,
    markdown::{fenced, sentence},
    properties::options,
};

mod include;
mod links;
mod node;
mod package;
mod platform;
mod target;
mod uses;

#[derive(Clone, Debug)]
pub enum ExampleUses {
    Node(&'static str),
    TypedNode {
        node: &'static str,
        type_name: &'static str,
    },
    TargetType(&'static str),
}

#[derive(Debug)]
pub struct ReferencePage {
    pub key: String,
    pub file_stem: String,
    pub sidebar_name: String,
    pub title: String,
    pub lead: String,
    pub details: String,
    pub example_uses: ExampleUses,
}

impl ReferencePage {
    pub fn link(&self) -> String {
        format!("/reference/{}", self.file_stem.trim_end_matches("index"))
    }

    pub(crate) fn to_markdown(&self, docs: &Path, marker: &str) -> io::Result<String> {
        let mut blocks = vec![
            marker.to_owned(),
            format!("# {}", self.title),
            self.lead.clone(),
        ];

        if let Some(example) = example_of(docs, &self.key)? {
            blocks.push(fenced("kdl", &example.text).trim_end().to_owned());
        }

        if !self.details.trim().is_empty() {
            blocks.push(self.details.trim().to_owned());
        }

        blocks.extend(links::guide_of(&self.key));

        Ok(format!("{}\n", blocks.join("\n\n")))
    }
}

pub fn reference_pages() -> Vec<ReferencePage> {
    let root = Manifest::describe();
    let child = |name: &str| -> NodeDescription {
        root.child(name)
            .unwrap_or_else(|| panic!("mcman.kdl has no `{name}` node to document"))
    };

    let mut pages = vec![node::manifest_page(&root)];
    pages.extend(uses::pages(&child("use")));
    pages.extend(platform::pages(&child("platform")));
    pages.extend(target::pages(&child("target")));
    pages.push(node::page(&child("dir")));
    pages.push(package::page(&child("package")));
    pages.extend(include::pages(&child("include")));
    pages.push(node::page(&child("group")));
    pages.push(node::page(&child("meta")));

    pages
}

fn lead(meaning: &str) -> String {
    sentence(meaning)
}

fn options_section(entries: &[DescribedEntry]) -> String {
    match entries.is_empty() {
        true => String::new(),
        false => format!("## Options\n\n{}", options(entries)),
    }
}
