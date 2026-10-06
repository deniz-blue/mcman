use kdl::KdlNode;

use crate::{
    core::{
        kdl::{
            push_child, push_children, reject_node, Errors, KdlMaybeRead, KdlNamedNode, KdlRead,
            KdlWrite, Reader,
        },
        relative_path::RelativePath,
    },
    lockfile::{DeclaredPackage, LockedAddon, LockedInclude},
    manifest::{EntryKind, Include, TargetMeta, TargetType},
    package::Package,
    platform::Platform,
    store::PackageId,
};

const TARGET_NODES: &[&str] = &[
    TargetMeta::NODE_NAME,
    EntryKind::Platform.node_name(),
    EntryKind::Runtime.node_name(),
    EntryKind::Use.node_name(),
    EntryKind::Include.node_name(),
    EntryKind::Package.node_name(),
];

pub struct PackageEntry<'a> {
    pub id: PackageId,
    pub label: String,
    pub directory: &'a RelativePath,
    pub package: &'a Package,
    pub include: Option<&'a Include>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct LockedTarget {
    pub name: String,
    pub kind: TargetType,
    pub platforms: Vec<Platform>,
    pub runtimes: Vec<LockedAddon>,
    pub addons: Vec<LockedAddon>,
    pub includes: Vec<LockedInclude>,
    pub packages: Vec<DeclaredPackage>,
    pub meta: TargetMeta,
}

impl LockedTarget {
    pub fn package_entries(&self) -> impl Iterator<Item = PackageEntry<'_>> {
        let addons = self.addons.iter().flat_map(|addon| {
            package_entries(
                EntryKind::Use.label(&addon.resolved),
                &addon.directory,
                &addon.packages,
                None,
            )
        });
        let includes = self.includes.iter().flat_map(|include| {
            package_entries(
                EntryKind::Include.label(&include.resolved),
                &include.directory,
                &include.packages,
                Some(&include.resolved),
            )
        });
        let declared = self.packages.iter().map(|declared| PackageEntry {
            id: declared.package.id(),
            label: EntryKind::Package.label(&declared.name),
            directory: &declared.directory,
            package: &declared.package,
            include: None,
        });

        addons.chain(includes).chain(declared)
    }

    pub(super) fn read(node: &KdlNode, errors: &mut Errors) -> Self {
        let mut reader = Reader::new(node, errors);
        let name = reader.required_argument("target name");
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

            match EntryKind::from_node_name(name) {
                Some(EntryKind::Platform) => target.platforms.extend(Platform::read(child, errors)),
                Some(EntryKind::Runtime) => {
                    target.runtimes.extend(LockedAddon::read(child, errors))
                }
                Some(EntryKind::Use) => target.addons.extend(LockedAddon::read(child, errors)),
                Some(EntryKind::Include) => {
                    target.includes.extend(LockedInclude::read(child, errors))
                }
                Some(EntryKind::Package) => {
                    target.packages.push(DeclaredPackage::read(child, errors))
                }
                None if name == TargetMeta::NODE_NAME => {
                    target.meta.extend(&TargetMeta::read_node(child, errors))
                }
                None => reject_node(child, errors, TARGET_NODES),
            }
        }

        target
    }
}

impl KdlNamedNode for LockedTarget {
    const NODE_NAME: &'static str = "target";
}

impl KdlWrite for LockedTarget {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.name.as_str());
        self.kind.write(node);

        if !self.meta.is_empty() {
            push_child(node, self.meta.to_named_kdl());
        }

        push_children(node, EntryKind::Platform.node_name(), &self.platforms);
        push_children(node, EntryKind::Runtime.node_name(), &self.runtimes);
        push_children(node, EntryKind::Use.node_name(), &self.addons);
        push_children(node, EntryKind::Include.node_name(), &self.includes);
        push_children(node, EntryKind::Package.node_name(), &self.packages);
    }
}

fn package_entries<'a>(
    label: String,
    directory: &'a RelativePath,
    packages: &'a [Package],
    include: Option<&'a Include>,
) -> impl Iterator<Item = PackageEntry<'a>> {
    packages.iter().map(move |package| PackageEntry {
        id: package.id(),
        label: label.clone(),
        directory,
        package,
        include,
    })
}
