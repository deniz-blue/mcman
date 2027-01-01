use kdl::KdlNode;
use mcman_io::relative_path::RelativePath;
use mcman_kdl::{push_children, Errors, KdlMaybeRead, KdlNamedNode, KdlWrite, Reader};
use mcman_types::Side;

use crate::{
    addons::AddonSource,
    lockfile::{LockedAddon, LockedInclude, LockedPackage},
    manifest::{EntryNodeKind, TargetName, TARGET_NAME},
    package::{ResolvedPackage, ResolvedPackageHash},
    platform::Platform,
};

pub struct PackageEntry<'a> {
    pub id: ResolvedPackageHash,
    pub kind: EntryNodeKind,
    pub label: String,
    pub directory: &'a RelativePath,
    pub package: &'a ResolvedPackage,
    pub addon: Option<&'a AddonSource>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct LockedTarget {
    pub name: String,
    pub platforms: Vec<Platform>,
    pub addons: Vec<LockedAddon>,
    pub includes: Vec<LockedInclude>,
    pub packages: Vec<LockedPackage>,
}

impl LockedTarget {
    pub fn package_entries(&self, side: Side) -> impl Iterator<Item = PackageEntry<'_>> {
        let addons = self.addons.iter().flat_map(|addon| {
            package_entries(
                EntryNodeKind::Use,
                EntryNodeKind::Use.label(&addon.resolved),
                Some(&addon.resolved),
                &addon.directory,
                &addon.packages,
            )
        });
        let includes = self.includes.iter().flat_map(|include| {
            package_entries(
                EntryNodeKind::Include,
                include.resolved.label(),
                None,
                &include.directory,
                &include.packages,
            )
        });
        let declared = self.packages.iter().flat_map(|declared| {
            package_entries(
                EntryNodeKind::Package,
                EntryNodeKind::Package.label(&declared.resolved.name),
                None,
                &declared.directory,
                &declared.packages,
            )
        });

        addons
            .chain(includes)
            .chain(declared)
            .filter(move |entry| entry.package.meta.side.overlaps(side))
    }

    pub(super) fn read(node: &KdlNode, errors: &mut Errors) -> Self {
        let mut reader = Reader::new(node, errors);
        let name = reader
            .required_parsed_argument::<TargetName>(&TARGET_NAME)
            .map(|name| name.0)
            .unwrap_or_default();
        let children = reader.children();

        let mut target = Self {
            name,
            ..Self::default()
        };

        for child in children {
            if EntryNodeKind::from_node_name(child.name().value()) == Some(EntryNodeKind::Platform)
            {
                target.platforms.extend(Platform::read(child, errors));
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
        push_children(node, EntryNodeKind::Platform.node_name(), &self.platforms);
    }
}

fn package_entries<'a>(
    kind: EntryNodeKind,
    label: String,
    addon: Option<&'a AddonSource>,
    directory: &'a RelativePath,
    packages: &'a [ResolvedPackage],
) -> impl Iterator<Item = PackageEntry<'a>> {
    packages.iter().map(move |package| PackageEntry {
        id: package.id(),
        kind,
        label: label.clone(),
        directory,
        package,
        addon: addon.or(package.source.as_ref()),
    })
}
