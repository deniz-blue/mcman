use std::iter::once;

use kdl::KdlNode;
use mcman_io::relative_path::RelativePath;
use mcman_kdl::{reject_node, Errors, KdlMaybeRead, KdlNamedNode, KdlRead, Reader, Spanned};

use crate::{
    addons::{Addon, AddonMeta},
    platform::{Platform, Side},
};

mod entry;
mod fs;
mod include;
mod input;
mod meta;
mod package;
mod target;

pub use entry::EntryKind;
pub use fs::{CopyFile, SymlinkFile};
pub use include::{Include, MrpackInclude, PackwizInclude};
pub use input::{GitRequest, PackageInput};
pub use meta::TargetMeta;
pub use package::PackageDeclaration;
pub use target::{Target, TargetType, UnknownTargetType};

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Manifest {
    pub root: Group,
}

impl KdlRead for Manifest {
    fn read(reader: &mut Reader) -> Self {
        Self {
            root: Group::read(reader),
        }
    }
}

const GROUP_NODES: &[&str] = &[
    Group::NODE_NAME,
    Directory::NODE_NAME,
    Target::NODE_NAME,
    EntryKind::Use.node_name(),
    EntryKind::Package.node_name(),
    EntryKind::Runtime.node_name(),
    EntryKind::Platform.node_name(),
    EntryKind::Include.node_name(),
    TargetMeta::NODE_NAME,
    CopyFile::NODE_NAME,
    SymlinkFile::NODE_NAME,
];

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Group {
    pub label: Option<String>,
    pub platforms: Vec<Spanned<Platform>>,
    pub runtimes: Vec<Spanned<Addon>>,
    pub includes: Vec<Spanned<Include>>,
    pub directories: Vec<Directory>,
    pub targets: Vec<Spanned<Target>>,
    pub subgroups: Vec<Group>,
    pub meta: TargetMeta,
}

impl KdlNamedNode for Group {
    const NODE_NAME: &'static str = "group";
}

impl KdlRead for Group {
    fn read(reader: &mut Reader) -> Self {
        let mut group = Self {
            label: reader.argument(),
            ..Self::default()
        };
        let mut target_root = Directory::default();

        reader.required_children("group must have children");

        for node in reader.children() {
            let errors = reader.errors();

            match node.name().value() {
                Directory::NODE_NAME => group.directories.extend(Directory::read_with_nested(
                    node,
                    &RelativePath::root(),
                    &AddonMeta::default(),
                    errors,
                )),
                Target::NODE_NAME => group.targets.push(Target::read_spanned(node, errors)),
                Group::NODE_NAME => group.subgroups.push(Group::read_node(node, errors)),
                TargetMeta::NODE_NAME => group.meta.extend(&TargetMeta::read_node(node, errors)),
                name => match EntryKind::from_node_name(name) {
                    Some(EntryKind::Runtime) => {
                        group.runtimes.extend(Addon::read_spanned(node, errors))
                    }
                    Some(EntryKind::Platform) => {
                        group.platforms.extend(Platform::read_spanned(node, errors))
                    }
                    Some(EntryKind::Include) => {
                        group.includes.extend(Include::read_spanned(node, errors))
                    }
                    _ => {
                        if !target_root.read_entry(node, errors) {
                            reject_node(node, errors, GROUP_NODES);
                        }
                    }
                },
            }
        }

        if !target_root.is_empty() {
            group.directories.push(target_root);
        }

        group
    }
}

fn read_directory_addon(node: &KdlNode, errors: &mut Errors) -> Option<Spanned<Addon>> {
    if Reader::new(node, errors).next_argument_is(GitRequest::TYPE_NAME) {
        errors.push(
            node.span(),
            "`use git` only works inside a `package`, which picks files from the checkout with `artifact`",
        );
        return None;
    }

    Addon::read_spanned(node, errors)
}

const DIR_NODES: &[&str] = &[
    Directory::NODE_NAME,
    EntryKind::Use.node_name(),
    EntryKind::Package.node_name(),
    CopyFile::NODE_NAME,
    SymlinkFile::NODE_NAME,
];

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Directory {
    pub path: RelativePath,
    pub addons: Vec<Spanned<Addon>>,
    pub packages: Vec<Spanned<PackageDeclaration>>,
    pub copies: Vec<Spanned<CopyFile>>,
    pub symlinks: Vec<Spanned<SymlinkFile>>,
}

impl KdlNamedNode for Directory {
    const NODE_NAME: &'static str = "dir";
}

impl Directory {
    pub fn is_empty(&self) -> bool {
        self.addons.is_empty()
            && self.packages.is_empty()
            && self.copies.is_empty()
            && self.symlinks.is_empty()
    }

    pub(crate) fn retain_installed_on(&mut self, target_side: Option<Side>) {
        self.addons
            .retain(|addon| addon.meta.installs_on(target_side));
        self.packages
            .retain(|package| package.meta.installs_on(target_side));
    }

    fn inherit(&mut self, enclosing: &AddonMeta) {
        for addon in &mut self.addons {
            addon.value.meta = addon.value.meta.or(enclosing);
        }

        for package in &mut self.packages {
            package.value.meta = package.value.meta.or(enclosing);
        }
    }

    fn read_with_nested(
        node: &KdlNode,
        parent: &RelativePath,
        enclosing: &AddonMeta,
        errors: &mut Errors,
    ) -> Vec<Self> {
        let mut reader = Reader::new(node, errors);
        let path_in_parent: RelativePath = reader.parsed_argument().unwrap_or_default();
        let meta = AddonMeta::read(&mut reader).or(enclosing);
        let children = reader.children();
        reader.reject_unread();

        let mut directory = Self {
            path: parent.join(&path_in_parent),
            ..Self::default()
        };
        let mut nested = Vec::new();

        for child in children {
            let name = child.name().value();

            if name == Self::NODE_NAME {
                nested.extend(Self::read_with_nested(
                    child,
                    &directory.path,
                    &meta,
                    errors,
                ));
            } else if meta != AddonMeta::default()
                && matches!(name, CopyFile::NODE_NAME | SymlinkFile::NODE_NAME)
            {
                errors.push(
                    child.span(),
                    format!("`{name}` takes no `meta:` property yet, so it cannot sit in a `dir` that sets one"),
                );
            } else if !directory.read_entry(child, errors) {
                reject_node(child, errors, DIR_NODES);
            }
        }

        directory.inherit(&meta);

        once(directory)
            .filter(|directory| !directory.is_empty())
            .chain(nested)
            .collect()
    }

    fn read_entry(&mut self, node: &KdlNode, errors: &mut Errors) -> bool {
        match node.name().value() {
            CopyFile::NODE_NAME => self.copies.push(CopyFile::read_spanned(node, errors)),
            SymlinkFile::NODE_NAME => self.symlinks.push(SymlinkFile::read_spanned(node, errors)),
            name => match EntryKind::from_node_name(name) {
                Some(EntryKind::Use) => self.addons.extend(read_directory_addon(node, errors)),
                Some(EntryKind::Package) => self
                    .packages
                    .push(PackageDeclaration::read_spanned(node, errors)),
                _ => return false,
            },
        }

        true
    }
}
