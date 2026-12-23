use std::fmt;

use kdl::KdlNode;
use mcman_io::relative_path::RelativePath;
use mcman_kdl::{
    push_child, push_children, write_entries, ChildNode, EntryDescription, KdlMaybeRead,
    KdlNamedNode, KdlRead, KdlWrite, Reader, Spanned, ValueKind,
};

use crate::{
    addons::{AddonMeta, AddonSource},
    manifest::EntryKind,
    package::{build::PackageBuild, kdl_hash},
};

const NAME: EntryDescription = EntryDescription::new(
    "package name",
    ValueKind::Text,
    "name the package",
);
const SELECTED: EntryDescription =
    EntryDescription::new("source path", ValueKind::Text, "pick the file or folder to keep");
const DESTINATION: EntryDescription = EntryDescription::new(
    "destination",
    ValueKind::Text,
    "save it under another name",
).with_default("the same name");

const PACKAGE_CHILDREN: &[ChildNode<Package>] = &[
    ChildNode::maybe::<AddonSource>(|package, node, errors| {
        package
            .inputs
            .extend(AddonSource::read_spanned(node, errors))
    }),
    ChildNode::of::<PackageBuild>(|package, node, errors| {
        if package.build.is_some() {
            errors.push(node.span(), "a package may only have one `build`");
        }

        package.build = Some(PackageBuild::read_node(node, errors));
    }),
    ChildNode::of::<PackageSelection>(|package, node, errors| {
        package
            .selections
            .push(PackageSelection::read_node(node, errors))
    }),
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
    const MEANING: &'static str = "keeps a file from the package";
}

impl KdlRead for PackageSelection {
    fn read(reader: &mut Reader) -> Self {
        let selection = Self {
            from: reader
                .required_parsed_argument(&SELECTED)
                .unwrap_or_default(),
            to: reader.parsed_argument(&DESTINATION),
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

impl KdlNamedNode for Package {
    const NODE_NAME: &'static str = "package";
    const MEANING: &'static str = "builds files from source, or picks some out of a repository";
}

impl KdlRead for Package {
    fn read(reader: &mut Reader) -> Self {
        let name = reader.required_argument(&NAME);
        let meta = AddonMeta::read(reader);
        reader.required_children("package must have children");
        let span = reader.span();

        let mut declaration = Self {
            name,
            inputs: Vec::new(),
            build: None,
            selections: Vec::new(),
            meta,
        };

        reader.children_by(&mut declaration, PACKAGE_CHILDREN);

        if declaration.build.is_some() && declaration.selections.is_empty() {
            reader
                .errors()
                .push(span, "a package with a `build` needs a `select` to keep");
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
