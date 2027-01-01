use std::fmt;

use kdl::KdlNode;
use mcman_io::relative_path::RelativePath;
use mcman_kdl::{
    push_child, push_children, write_entries, ChildNode, EntryDescription, Errors, KdlNamedNode,
    KdlRead, KdlWrite, Reader, Spanned, ValueKind,
};

use crate::{
    addons::{git::GitAddon, AddonMeta, AddonSource},
    lockfile::line_of,
    manifest::{
        directory::{DirectoryReading, FOLDER},
        Directory, EntryNodeKind,
    },
    package::build::PackageBuild,
};

const NAME: EntryDescription =
    EntryDescription::new("package name", ValueKind::Text, "Package name");
const SELECTED: EntryDescription = EntryDescription::new(
    "source path",
    ValueKind::Text,
    "File or folder path in the package",
);
const DESTINATION: EntryDescription =
    EntryDescription::new("destination", ValueKind::Text, "Output file name")
        .with_default("Same name");

const INPUT_DIRECTORY_CHILDREN: &[ChildNode<()>] = &[
    ChildNode {
        name: Directory::NODE_NAME,
        meaning: Directory::MEANING,
        ask: describe_input_directory,
        read: |(), _, _| {},
    },
    ChildNode::maybe::<AddonSource>(|(), _, _| {}),
];

fn describe_input_directory(reader: &mut Reader) {
    reader.parsed_argument::<RelativePath>(&FOLDER);
    reader.children_by(&mut (), INPUT_DIRECTORY_CHILDREN);
}

const PACKAGE_CHILDREN: &[ChildNode<Package>] = &[
    ChildNode::maybe::<AddonSource>(|package, node, errors| {
        let mut reader = Reader::new(node, errors);
        if let Some(source) = AddonSource::read_to_install(&mut reader) {
            reader.reject_unread();
            let input = PackageInput {
                directory: RelativePath::root(),
                source,
            };
            package.inputs.push(Spanned::new(input, node.span()));
        }
    }),
    ChildNode {
        name: Directory::NODE_NAME,
        meaning: Directory::MEANING,
        ask: describe_input_directory,
        read: |package, node, errors| {
            let read = DirectoryReading::read_spanned(node, errors);
            let root = RelativePath::root();
            for directory in Directory::flattened(read, &root, &AddonMeta::default()) {
                package.take_inputs(directory, errors);
            }
        },
    },
    ChildNode::of::<PackageBuild>(|package, node, errors| {
        if package.build.is_some() {
            errors.push(node.span(), "a package may only have one `build`");
        }

        package.build = Some(PackageBuild::read_node(node, errors));
    }),
    ChildNode::of::<PackageSelection>(|package, node, errors| {
        package
            .selections
            .push(PackageSelection::read_node(node, errors));
    }),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    pub name: String,
    pub inputs: Vec<Spanned<PackageInput>>,
    pub build: Option<PackageBuild>,
    pub selections: Vec<PackageSelection>,
    pub meta: AddonMeta,
}

impl Package {
    pub fn reads_local_files(&self) -> bool {
        self.inputs
            .iter()
            .any(|input| !input.value.source.is_pinned_by_lockfile())
    }

    fn refuse_repositories_sharing_a_folder(&self, errors: &mut Errors) {
        for (index, input) in self.inputs.iter().enumerate() {
            let Some(second) = input.value.whole_repository() else {
                continue;
            };
            let directory = &input.value.directory;
            let mut earlier = self.inputs[..index]
                .iter()
                .filter(|earlier| earlier.value.directory == *directory);
            let Some(first) = earlier.find_map(|earlier| earlier.value.whole_repository()) else {
                continue;
            };
            let own = RelativePath::parse(second.repository_name()).unwrap_or_default();
            let moved = PackageInput {
                directory: directory.join(&own),
                source: input.value.source.clone(),
            };
            let folder = if directory.is_root() {
                "the package's folder".to_owned()
            } else {
                format!("`{directory}`")
            };

            errors.push(
                input.span,
                format!(
                    "`{}` and `{}` are both whole repositories in {folder}, and two can't share a folder, write:\n  {}",
                    first.url,
                    second.url,
                    line_of(&moved.to_node()),
                ),
            );
        }
    }

    fn take_inputs(&mut self, directory: Spanned<Directory>, errors: &mut Errors) {
        let Directory {
            path,
            addons,
            packages,
        } = directory.value;
        for package in packages {
            errors.push(package.span, "a `package` can't be inside a `package`");
        }
        for addon in addons {
            if addon.value.meta != AddonMeta::default() {
                errors.push(
                    addon.span,
                    "a package's inputs take no `meta:`, write it on the `package`",
                );
            }
            let input = PackageInput {
                directory: path.clone(),
                source: addon.value.source,
            };
            self.inputs.push(Spanned::new(input, addon.span));
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageInput {
    pub directory: RelativePath,
    pub source: AddonSource,
}

impl PackageInput {
    fn whole_repository(&self) -> Option<&GitAddon> {
        let AddonSource::Git(repository) = &self.source else {
            return None;
        };

        repository.path.is_root().then_some(repository)
    }

    pub fn to_node(&self) -> KdlNode {
        let used = self.source.to_kdl(EntryNodeKind::Use.node_name());
        if self.directory.is_root() {
            return used;
        }
        let mut directory = KdlNode::new(Directory::NODE_NAME);
        directory.push(self.directory.to_string());
        push_child(&mut directory, used);

        directory
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageSelection {
    pub from: RelativePath,
    pub to: Option<RelativePath>,
}

impl KdlNamedNode for PackageSelection {
    const NODE_NAME: &'static str = "select";
    const MEANING: &'static str = "Pick files from the package";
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

impl KdlNamedNode for Package {
    const NODE_NAME: &'static str = "package";
    const MEANING: &'static str = "Define a process to obtain files";
}

impl KdlRead for Package {
    fn read(reader: &mut Reader) -> Self {
        let name = reader.required_argument(&NAME);
        let mut meta = AddonMeta::read_for_several_files(reader);
        meta.download_url = AddonMeta::read_download_url(reader);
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
        declaration.refuse_repositories_sharing_a_folder(reader.errors());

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
            push_child(node, input.value.to_node());
        }

        if let Some(build) = &self.build {
            push_child(node, build.to_named_kdl());
        }

        push_children(node, PackageSelection::NODE_NAME, &self.selections);
    }
}
