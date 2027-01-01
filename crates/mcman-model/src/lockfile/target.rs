use mcman_io::relative_path::RelativePath;
use mcman_types::Side;

use crate::{
    addons::AddonSource,
    lockfile::{LockedAddon, LockedInclude, LockedPackage},
    manifest::EntryNodeKind,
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
                addon.line.clone(),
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
