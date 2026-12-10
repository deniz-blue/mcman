use std::fmt;

use kdl::KdlNode;
use mcman_io::relative_path::RelativePath;
use mcman_kdl::{
    push_child, push_children, reject_node, write_entries, KdlMaybeRead, KdlNamedNode, KdlRead,
    KdlWrite, Reader, Spanned,
};

use crate::{
    addons::{AddonMeta, AddonSource},
    manifest::EntryKind,
    package::{build::PackageBuild, kdl_hash},
};

const DECLARATION_NODES: &[&str] = &[
    EntryKind::Use.node_name(),
    PackageBuild::NODE_NAME,
    PackageSelection::NODE_NAME,
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    pub name: String,
    pub inputs: Vec<Spanned<AddonSource>>,
    pub build: Option<PackageBuild>,
    pub selections: Vec<PackageSelection>,
    pub meta: AddonMeta,
}

impl Package {
    pub fn reads_local_files(&self) -> bool {
        self.inputs
            .iter()
            .any(|input| !input.value.is_pinned_by_lockfile())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageSelection {
    pub from: RelativePath,
    pub to: Option<RelativePath>,
}

impl KdlNamedNode for PackageSelection {
    const NODE_NAME: &'static str = "select";
}

impl KdlRead for PackageSelection {
    fn read(reader: &mut Reader) -> Self {
        let selection = Self {
            from: reader
                .required_parsed_argument("source path")
                .unwrap_or_default(),
            to: reader.parsed_argument(),
        };

        if selection.to.is_none() && selection.from.file_name().is_none() {
            reader
                .reject("`select` needs a destination when its source has no file name".to_owned());
        }

        selection
    }
}

impl KdlWrite for PackageSelection {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.from.to_string());

        if let Some(to) = &self.to {
            node.push(to.to_string());
        }
    }
}

impl PackageSelection {
    pub fn destination(&self) -> RelativePath {
        match &self.to {
            Some(to) => to.clone(),
            None => self.from.without_parent(),
        }
    }
}

impl Package {
    pub fn content_hash(&self) -> String {
        let content = Self {
            meta: AddonMeta::default(),
            ..self.clone()
        };

        kdl_hash(content.to_kdl(EntryKind::Package.node_name()))
            .to_hex()
            .to_string()
    }
}

impl KdlRead for Package {
    fn read(reader: &mut Reader) -> Self {
        let name = reader.required_argument("package name");
        let meta = AddonMeta::read(reader);
        reader.required_children("package must have children");
        let children = reader.children();
        let span = reader.span();
        let errors = reader.errors();

        let mut declaration = Self {
            name,
            inputs: Vec::new(),
            build: None,
            selections: Vec::new(),
            meta,
        };

        for child in children {
            match child.name().value() {
                PackageBuild::NODE_NAME => {
                    if declaration.build.is_some() {
                        errors.push(child.span(), "a package may only have one `build`");
                    }

                    declaration.build = Some(PackageBuild::read_node(child, errors));
                }
                PackageSelection::NODE_NAME => declaration
                    .selections
                    .push(PackageSelection::read_node(child, errors)),
                name if EntryKind::from_node_name(name) == Some(EntryKind::Use) => declaration
                    .inputs
                    .extend(AddonSource::read_spanned(child, errors)),
                _ => reject_node(child, errors, DECLARATION_NODES),
            }
        }

        if declaration.build.is_some() && declaration.selections.is_empty() {
            errors.push(span, "a package with a `build` needs a `select` to keep");
        }

        declaration
    }
}

impl fmt::Display for Package {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_entries(self, f)
    }
}

impl KdlWrite for Package {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.name.as_str());
        self.meta.write(node);

        for input in &self.inputs {
            push_child(node, input.value.to_kdl(EntryKind::Use.node_name()));
        }

        if let Some(build) = &self.build {
            push_child(node, build.to_named_kdl());
        }

        push_children(node, PackageSelection::NODE_NAME, &self.selections);
    }
}
