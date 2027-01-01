use kdl::{KdlDocument, KdlNode};
use mcman_io::relative_path::RelativePath;
use mcman_kdl::{push_child, push_children, KdlMaybeRead, KdlNamedNode, KdlRead, KdlWrite, Reader};

use crate::{
    addons::{AddonSource, PackageMeta},
    lockfile::DIRECTORY,
    manifest::{Exclude, Include},
    package::ResolvedPackage,
};

const DECLARATION_CHILDREN: [&str; 2] = [AddonSource::NODE_NAME, Exclude::NODE_NAME];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Locked<D> {
    pub line: String,
    pub resolved: D,
    pub directory: RelativePath,
    pub packages: Vec<ResolvedPackage>,
}

pub type LockedAddon = Locked<AddonSource>;
pub type LockedInclude = Locked<Include>;

impl<D> Locked<D> {
    pub fn with_meta(mut self, meta: &PackageMeta) -> Self {
        for package in &mut self.packages {
            package.meta = meta.clone();
        }

        self
    }

    fn only_package_with_children(&self) -> Option<(&ResolvedPackage, KdlNode)> {
        let [package] = self.packages.as_slice() else {
            return None;
        };
        if package.source.is_some() {
            return None;
        }
        let written = package.to_named_kdl();
        let has_children = written
            .children()
            .is_some_and(|children| !children.nodes().is_empty());

        has_children.then_some((package, written))
    }
}

impl<D: KdlMaybeRead> KdlMaybeRead for Locked<D> {
    fn read_with(reader: &mut Reader) -> Option<Self> {
        reader.skip_children_except(&DECLARATION_CHILDREN);
        let resolved = D::read_with(reader)?;
        let directory = reader.parsed_property(&DIRECTORY).unwrap_or_default();
        let children: Vec<&KdlNode> = reader
            .children()
            .iter()
            .filter(|child| !DECLARATION_CHILDREN.contains(&child.name().value()))
            .collect();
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
            let meta = PackageMeta::read(reader);

            vec![ResolvedPackage::read_children(
                &children,
                reader.errors(),
                meta,
            )]
        };

        Some(Self {
            line: String::new(),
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
            node.push((DIRECTORY.name, self.directory.to_string()));
        }

        match self.only_package_with_children() {
            Some((package, written)) => {
                package.meta.write(node);
                for child in written
                    .children()
                    .map(KdlDocument::nodes)
                    .unwrap_or_default()
                {
                    push_child(node, child.clone());
                }
            }
            None => push_children(node, ResolvedPackage::NODE_NAME, &self.packages),
        }
    }
}
