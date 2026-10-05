use std::collections::BTreeMap;

use kdl::KdlNode;

use crate::{
    addons::Addon,
    core::{
        kdl::{reject_node, Errors, KdlMaybeRead, KdlRead, Reader, Spanned},
        relative_path::RelativePath,
    },
    platform::Platform,
};

mod fs;
mod include;
mod input;
mod package;
mod target;

pub use fs::{CopyFile, SymlinkFile};
pub use include::{Include, MrpackInclude, PackwizInclude};
pub use input::{GitRequest, PackageInput};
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

const GROUP_NODES: &str =
    "group, dir, target, use, package, runtime, platform, include, meta, fs:copy, fs:symlink";

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Group {
    pub label: Option<String>,
    pub platforms: Vec<Spanned<Platform>>,
    pub runtimes: Vec<Spanned<Addon>>,
    pub includes: Vec<Spanned<Include>>,
    pub directories: Vec<Directory>,
    pub targets: Vec<Spanned<Target>>,
    pub subgroups: Vec<Group>,
    pub meta: BTreeMap<String, String>,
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
                "dir" => group.directories.push(Directory::read(node, errors)),
                "target" => group.targets.push(Target::read_spanned(node, errors)),
                "group" => group.subgroups.push(Group::read_node(node, errors)),
                "runtime" => group.runtimes.extend(Addon::read_spanned(node, errors)),
                "platform" => group.platforms.extend(Platform::read_spanned(node, errors)),
                "include" => group.includes.extend(Include::read_spanned(node, errors)),
                "meta" => group.meta.extend(read_meta(node, errors)),
                _ => {
                    if !target_root.read_entry(node, errors) {
                        reject_node(node, errors, GROUP_NODES);
                    }
                }
            }
        }

        if !target_root.is_empty() {
            group.directories.push(target_root);
        }

        group
    }
}

fn read_meta(node: &KdlNode, errors: &mut Errors) -> BTreeMap<String, String> {
    let mut reader = Reader::new(node, errors);
    let meta = reader.properties();
    reader.reject_unread();

    meta
}

fn read_placed_addon(node: &KdlNode, errors: &mut Errors) -> Option<Spanned<Addon>> {
    if Reader::new(node, errors).next_argument_is(GitRequest::TYPE_NAME) {
        errors.push(
            node.span(),
            "`use git` only works inside a `package`, which picks files from the checkout with `artifact`",
        );
        return None;
    }

    Addon::read_spanned(node, errors)
}

const DIR_NODES: &str = "use, package, fs:copy, fs:symlink";

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Directory {
    pub path: RelativePath,
    pub addons: Vec<Spanned<Addon>>,
    pub packages: Vec<Spanned<PackageDeclaration>>,
    pub copies: Vec<Spanned<CopyFile>>,
    pub symlinks: Vec<Spanned<SymlinkFile>>,
}

impl Directory {
    pub fn is_empty(&self) -> bool {
        self.addons.is_empty()
            && self.packages.is_empty()
            && self.copies.is_empty()
            && self.symlinks.is_empty()
    }

    fn read(node: &KdlNode, errors: &mut Errors) -> Self {
        let mut reader = Reader::new(node, errors);
        let path = reader.parsed_argument().unwrap_or_default();
        let children = reader.children();
        reader.reject_unread();

        let mut directory = Self {
            path,
            ..Self::default()
        };

        for child in children {
            if !directory.read_entry(child, errors) {
                reject_node(child, errors, DIR_NODES);
            }
        }

        directory
    }

    fn read_entry(&mut self, node: &KdlNode, errors: &mut Errors) -> bool {
        match node.name().value() {
            "use" => self.addons.extend(read_placed_addon(node, errors)),
            "package" => self
                .packages
                .push(PackageDeclaration::read_spanned(node, errors)),
            "fs:copy" => self.copies.push(CopyFile::read_spanned(node, errors)),
            "fs:symlink" => self.symlinks.push(SymlinkFile::read_spanned(node, errors)),
            _ => return false,
        }

        true
    }
}
