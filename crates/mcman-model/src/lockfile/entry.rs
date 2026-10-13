use kdl::KdlNode;
use mcman_io::relative_path::RelativePath;
use mcman_kdl::{push_children, KdlMaybeRead, KdlNamedNode, KdlRead, KdlWrite, Reader};

use crate::{
    addons::{AddonMeta, AddonSource},
    lockfile::DIRECTORY_PROPERTY,
    manifest::Include,
    package::{FileSource, ResolvedPackage},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Locked<D> {
    pub resolved: D,
    pub directory: RelativePath,
    pub packages: Vec<ResolvedPackage>,
}

pub type LockedAddon = Locked<AddonSource>;
pub type LockedInclude = Locked<Include>;

impl<D> Locked<D> {
    fn only_package_with_children(&self) -> Option<(&ResolvedPackage, KdlNode)> {
        let [package] = self.packages.as_slice() else {
            return None;
        };
        let written = package.to_named_kdl();
        let has_children = written
            .children()
            .is_some_and(|children| !children.nodes().is_empty());

        has_children.then_some((package, written))
    }
}

impl<D: KdlMaybeRead> KdlMaybeRead for Locked<D> {
    fn read_with(reader: &mut Reader) -> Option<Self> {
        let resolved = D::read_with(reader)?;
        let directory = reader
            .parsed_property(DIRECTORY_PROPERTY)
            .unwrap_or_default();
        let children: Vec<&KdlNode> = reader.children().iter().collect();
        let lists_packages = children
            .iter()
            .any(|child| child.name().value() == ResolvedPackage::NODE_NAME);

        let packages = if lists_packages {
            let errors = reader.errors();

            children
                .into_iter()
                .filter_map(|child| match child.name().value() {
                    ResolvedPackage::NODE_NAME => Some(ResolvedPackage::read_node(child, errors)),
                    name => {
                        errors.push(
                            child.span(),
                            format!("`{name}` sits beside a `package`, so it belongs inside one"),
                        );
                        None
                    }
                })
                .collect()
        } else if children.is_empty() {
            Vec::new()
        } else {
            let meta = AddonMeta::read(reader);

            vec![ResolvedPackage {
                source: FileSource::read_children(&children, reader.errors()),
                meta,
            }]
        };

        Some(Self {
            resolved,
            directory,
            packages,
        })
    }
}

impl<D: KdlWrite> KdlWrite for Locked<D> {
    fn write(&self, node: &mut KdlNode) {
        self.resolved.write(node);

        if !self.directory.is_root() {
            node.push((DIRECTORY_PROPERTY, self.directory.to_string()));
        }

        match self.only_package_with_children() {
            Some((package, written)) => {
                package.meta.write(node);
                node.set_children(written.children().cloned().unwrap_or_default());
            }
            None => push_children(node, ResolvedPackage::NODE_NAME, &self.packages),
        }
    }
}
