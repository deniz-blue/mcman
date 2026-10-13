use std::path::{Path, PathBuf};

use kdl::KdlNode;
use mcman_kdl::{
    push_child, push_children, reject_node, Errors, KdlMaybeRead, KdlNamedNode, KdlRead, KdlWrite,
    Reader,
};

use crate::manifest::EntryKind;

mod entry;
mod package;
mod target;

pub use entry::{Locked, LockedAddon, LockedInclude};
pub use package::{DeclaredPackage, LockedPackage};
pub use target::{LockedTarget, PackageEntry};

pub const LOCKFILE_VERSION: u64 = 1;

const LOCKFILE_NAME: &str = "mcman.lock";
const LOCKFILE_NODES: &[&str] = &[
    LockfileHeader::NODE_NAME,
    LockedTarget::NODE_NAME,
    EntryKind::Use.node_name(),
    EntryKind::Include.node_name(),
    EntryKind::Package.node_name(),
];
const DIRECTORY_PROPERTY: &str = "lock:dir";
const TARGETS_PROPERTY: &str = "lock:targets";

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Lockfile {
    pub header: LockfileHeader,
    pub targets: Vec<LockedTarget>,
}

impl Lockfile {
    pub fn with_targets(self, targets: Vec<LockedTarget>) -> Lockfile {
        let header = LockfileHeader {
            version: LOCKFILE_VERSION,
        };

        Lockfile { header, targets }
    }

    pub fn target(&self, name: &str) -> Option<&LockedTarget> {
        self.targets.iter().find(|target| target.name == name)
    }
}

impl KdlRead for Lockfile {
    fn read(reader: &mut Reader) -> Self {
        let children = reader.children();
        let Some(header) = reader.required_child(LockfileHeader::NODE_NAME) else {
            return Self::default();
        };
        let errors = reader.errors();
        let header_span = header.span();
        let header = LockfileHeader::read_node(header, errors);

        if header.version != LOCKFILE_VERSION {
            errors.push(
                header_span,
                format!(
                    "this lockfile is version {}, but this mcman reads version {LOCKFILE_VERSION}",
                    header.version
                ),
            );
            return Self::default();
        }

        let mut lockfile = Self {
            header,
            ..Self::default()
        };

        for node in children {
            if node.name().value() == LockedTarget::NODE_NAME {
                lockfile.targets.push(LockedTarget::read(node, errors));
            }
        }

        let targets = &mut lockfile.targets;

        for node in children {
            match node.name().value() {
                LockfileHeader::NODE_NAME | LockedTarget::NODE_NAME => {}
                name => match EntryKind::from_node_name(name) {
                    Some(EntryKind::Use) => {
                        read_entry(node, errors, targets, |target| &mut target.addons)
                    }
                    Some(EntryKind::Include) => {
                        read_entry(node, errors, targets, |target| &mut target.includes)
                    }
                    Some(EntryKind::Package) => {
                        read_entry(node, errors, targets, |target| &mut target.packages)
                    }
                    _ => reject_node(node, errors, LOCKFILE_NODES),
                },
            }
        }

        lockfile
    }
}

impl KdlWrite for Lockfile {
    fn write(&self, node: &mut KdlNode) {
        push_child(node, self.header.to_named_kdl());
        push_children(node, LockedTarget::NODE_NAME, &self.targets);
        push_entries(node, EntryKind::Use, &self.targets, |target| &target.addons);
        push_entries(node, EntryKind::Include, &self.targets, |target| {
            &target.includes
        });
        push_entries(node, EntryKind::Package, &self.targets, |target| {
            &target.packages
        });
    }
}

fn read_entry<D: KdlMaybeRead + Clone>(
    node: &KdlNode,
    errors: &mut Errors,
    targets: &mut [LockedTarget],
    entries_of: impl Fn(&mut LockedTarget) -> &mut Vec<Locked<D>>,
) {
    let mut reader = Reader::new(node, errors);
    let only_targets = reader.property(TARGETS_PROPERTY);
    let Some(entry) = Locked::<D>::read_with(&mut reader) else {
        return;
    };
    reader.reject_unread();

    for name in only_targets.iter().flat_map(|names| names.split(' ')) {
        if !targets.iter().any(|target| target.name == name) {
            errors.push(node.span(), format!("there is no target named `{name}`"));
        }
    }

    for target in targets {
        let is_in_target = only_targets
            .as_deref()
            .is_none_or(|names| names.split(' ').any(|name| name == target.name));

        if is_in_target {
            entries_of(target).push(entry.clone());
        }
    }
}

fn push_entries<D: KdlWrite + PartialEq>(
    node: &mut KdlNode,
    kind: EntryKind,
    targets: &[LockedTarget],
    entries_of: impl Fn(&LockedTarget) -> &Vec<Locked<D>>,
) {
    let mut merged: Vec<(&Locked<D>, Vec<&str>)> = Vec::new();

    for target in targets {
        let mut after_previous = 0;

        for entry in entries_of(target) {
            match merged.iter().position(|(written, _)| *written == entry) {
                Some(index) => {
                    merged[index].1.push(&target.name);
                    after_previous = index + 1;
                }
                None => {
                    merged.insert(after_previous, (entry, vec![&target.name]));
                    after_previous += 1;
                }
            }
        }
    }

    for (entry, names) in merged {
        let mut child = entry.to_kdl(kind.node_name());

        if names.len() != targets.len() {
            child.push((TARGETS_PROPERTY, names.join(" ")));
        }

        push_child(node, child);
    }
}

pub fn lockfile_path(manifest: &Path) -> PathBuf {
    manifest.with_file_name(LOCKFILE_NAME)
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct LockfileHeader {
    pub version: u64,
}

impl KdlNamedNode for LockfileHeader {
    const NODE_NAME: &'static str = "lock";
}

impl KdlRead for LockfileHeader {
    fn read(reader: &mut Reader) -> Self {
        Self {
            version: reader.unsigned_property("version").unwrap_or_default(),
        }
    }
}

impl KdlWrite for LockfileHeader {
    fn write(&self, node: &mut KdlNode) {
        node.push(("version", i128::from(self.version)));
    }
}
