use std::path::{Path, PathBuf};

use kdl::{KdlNode, KdlValue};
use mcman_kdl::{
    push_child, reject_node, EntryDescription, Errors, KdlMaybeRead, KdlNamedNode, KdlRead,
    KdlWrite, Reader, ValueKind,
};

use crate::manifest::EntryNodeKind;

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
    EntryNodeKind::Use.node_name(),
    EntryNodeKind::Include.node_name(),
    EntryNodeKind::Package.node_name(),
];
const DIRECTORY: EntryDescription = EntryDescription::new(
    "lock:dir",
    ValueKind::Text,
    "the folder the entry is installed into",
);
const TARGETS: EntryDescription = EntryDescription::new(
    "lock:targets",
    ValueKind::Text,
    "the targets that have the entry",
);
const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Number,
    "the lockfile's format version",
);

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

    pub fn has_the_same_targets_as(&self, other: &Lockfile) -> bool {
        let written = |lockfile: &Lockfile| {
            Lockfile::default()
                .with_targets(lockfile.targets.clone())
                .to_kdl_str()
        };

        written(self) == written(other)
    }
}

impl LockedTarget {
    pub fn has_the_same_contents_as(&self, other: &LockedTarget) -> bool {
        let alone = |target: &LockedTarget| Lockfile::default().with_targets(vec![target.clone()]);

        alone(self).has_the_same_targets_as(&alone(other))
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
                name => match EntryNodeKind::from_node_name(name) {
                    Some(EntryNodeKind::Use) => {
                        read_entry(node, errors, targets, |target| &mut target.addons);
                    }
                    Some(EntryNodeKind::Include) => {
                        read_entry(node, errors, targets, |target| &mut target.includes);
                    }
                    Some(EntryNodeKind::Package) => {
                        read_entry(node, errors, targets, |target| &mut target.packages);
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
        let mut targets: Vec<&LockedTarget> = self.targets.iter().collect();
        targets.sort_by(|one, other| one.name.cmp(&other.name));

        push_child(node, self.header.to_named_kdl());
        for target in &targets {
            push_child(node, target.to_named_kdl());
        }
        push_entries(node, EntryNodeKind::Use, &targets, |target| &target.addons);
        push_entries(node, EntryNodeKind::Include, &targets, |target| {
            &target.includes
        });
        push_entries(node, EntryNodeKind::Package, &targets, |target| {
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
    let only_targets = reader.property(&TARGETS);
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
    kind: EntryNodeKind,
    targets: &[&LockedTarget],
    entries_of: impl Fn(&LockedTarget) -> &Vec<Locked<D>>,
) {
    let mut merged: Vec<(&Locked<D>, Vec<&str>)> = Vec::new();

    for target in targets {
        for entry in entries_of(target) {
            match merged.iter_mut().find(|(written, _)| *written == entry) {
                Some((_, names)) if names.last() == Some(&target.name.as_str()) => {}
                Some((_, names)) => names.push(&target.name),
                None => merged.push((entry, vec![&target.name])),
            }
        }
    }

    let mut written: Vec<KdlNode> = merged
        .into_iter()
        .map(|(entry, names)| {
            let mut child = entry.to_kdl(kind.node_name());

            if names.len() != targets.len() {
                child.push((TARGETS.name, names.join(" ")));
            }

            child
        })
        .collect();
    written.sort_by_cached_key(identity_then_text);

    for child in written {
        push_child(node, child);
    }
}

fn identity_then_text(entry: &KdlNode) -> (Vec<String>, String, String) {
    let text_of = |value: &KdlValue| value.as_string().unwrap_or_default().to_owned();
    let source_and_id = entry
        .entries()
        .iter()
        .filter(|argument| argument.name().is_none())
        .map(|argument| text_of(argument.value()))
        .collect();
    let folder = entry.get(DIRECTORY.name).map(text_of).unwrap_or_default();

    (source_and_id, folder, entry.to_string())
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
    const MEANING: &'static str = "the lockfile's header";
}

impl KdlRead for LockfileHeader {
    fn read(reader: &mut Reader) -> Self {
        Self {
            version: reader.unsigned_property(&VERSION).unwrap_or_default(),
        }
    }
}

impl KdlWrite for LockfileHeader {
    fn write(&self, node: &mut KdlNode) {
        node.push((VERSION.name, i128::from(self.version)));
    }
}
