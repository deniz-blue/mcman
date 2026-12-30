use kdl::KdlNode;
use mcman_io::relative_path::RelativePath;
use mcman_kdl::{
    push_child, push_children, reject_node, Errors, KdlMaybeRead, KdlNamedNode, KdlRead, KdlWrite,
    Reader,
};

use crate::{
    lockfile::{LockedAddon, LockedInclude, LockedPackage},
    manifest::{EntryNodeKind, TargetMeta, TargetName, TargetType, TARGET_NAME},
    package::{ResolvedPackage, ResolvedPackageHash},
    platform::Platform,
};

const TARGET_NODES: &[&str] = &[TargetMeta::NODE_NAME, EntryNodeKind::Platform.node_name()];

pub struct PackageEntry<'a> {
    pub id: ResolvedPackageHash,
    pub kind: EntryNodeKind,
    pub label: String,
    pub directory: &'a RelativePath,
    pub package: &'a ResolvedPackage,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct LockedTarget {
    pub name: String,
    pub kind: TargetType,
    pub platforms: Vec<Platform>,
    pub addons: Vec<LockedAddon>,
    pub includes: Vec<LockedInclude>,
    pub packages: Vec<LockedPackage>,
    pub meta: TargetMeta,
}

impl LockedTarget {
    pub fn package_entries(&self) -> impl Iterator<Item = PackageEntry<'_>> {
        let addons = self.addons.iter().flat_map(|addon| {
            package_entries(
                EntryNodeKind::Use,
                EntryNodeKind::Use.label(&addon.resolved),
                &addon.directory,
                &addon.packages,
            )
        });
        let includes = self.includes.iter().flat_map(|include| {
            package_entries(
                EntryNodeKind::Include,
                include.resolved.label(),
                &include.directory,
                &include.packages,
            )
        });
        let declared = self.packages.iter().flat_map(|declared| {
            package_entries(
                EntryNodeKind::Package,
                EntryNodeKind::Package.label(&declared.resolved.name),
                &declared.directory,
                &declared.packages,
            )
        });

        addons.chain(includes).chain(declared)
    }

    pub(super) fn read(node: &KdlNode, errors: &mut Errors) -> Self {
        let mut reader = Reader::new(node, errors);
        let name = reader
            .required_parsed_argument::<TargetName>(&TARGET_NAME)
            .map(|name| name.0)
            .unwrap_or_default();
        let kind = TargetType::read(&mut reader);
        let children = reader.children();
        reader.reject_unread();

        let mut target = Self {
            name,
            kind,
            ..Self::default()
        };

        for child in children {
            let name = child.name().value();

            match EntryNodeKind::from_node_name(name) {
                Some(EntryNodeKind::Platform) => {
                    target.platforms.extend(Platform::read(child, errors));
                }
                _ if name == TargetMeta::NODE_NAME => {
                    target.meta.extend(&TargetMeta::read_node(child, errors));
                }
                _ => reject_node(child, errors, TARGET_NODES),
            }
        }

        target
    }
}

impl KdlNamedNode for LockedTarget {
    const NODE_NAME: &'static str = "target";
    const MEANING: &'static str = "a target, as locked";
}

impl KdlWrite for LockedTarget {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.name.as_str());
        self.kind.write(node);

        if !self.meta.is_empty() {
            push_child(node, self.meta.to_named_kdl());
        }

        push_children(node, EntryNodeKind::Platform.node_name(), &self.platforms);
    }
}

fn package_entries<'a>(
    kind: EntryNodeKind,
    label: String,
    directory: &'a RelativePath,
    packages: &'a [ResolvedPackage],
) -> impl Iterator<Item = PackageEntry<'a>> {
    packages.iter().map(move |package| PackageEntry {
        id: package.id(),
        kind,
        label: label.clone(),
        directory,
        package,
    })
}
