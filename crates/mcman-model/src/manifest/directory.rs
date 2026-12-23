use std::iter::once;

use mcman_io::relative_path::RelativePath;
use mcman_kdl::{
    ChildNode, EntryDescription, KdlMaybeRead, KdlNamedNode, KdlRead, Reader, Spanned, ValueKind,
};
use mcman_types::Side;

use crate::{
    addons::{Addon, AddonMeta},
    manifest::{Line, Package},
    value::ModelValue,
};

const FOLDER: EntryDescription = EntryDescription::new(
    "folder",
    ValueKind::Domain(&ModelValue::InstallFolder),
    "where its entries are installed, inside the folder around it",
);

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Directory {
    pub path: RelativePath,
    pub addons: Vec<Spanned<Addon>>,
    pub packages: Vec<Spanned<Package>>,
}

impl KdlNamedNode for Directory {
    const NODE_NAME: &'static str = "dir";
    const MEANING: &'static str = "a folder its entries are installed into";
}

#[derive(Default)]
pub(super) struct DirectoryReading {
    written: Directory,
    meta: AddonMeta,
    nested: Vec<Spanned<DirectoryReading>>,
}

impl KdlNamedNode for DirectoryReading {
    const NODE_NAME: &'static str = Directory::NODE_NAME;
    const MEANING: &'static str = Directory::MEANING;
}

const DIRECTORY_CHILDREN: &[ChildNode<DirectoryReading>] = &[
    ChildNode::of::<DirectoryReading>(|reading, node, errors| {
        let nested = DirectoryReading::read_spanned(node, errors);
        reading.nested.push(nested);
    }),
    ChildNode::maybe::<Addon>(|reading, node, errors| {
        let addon = Addon::read_spanned(node, errors);
        reading.written.addons.extend(addon);
    }),
    ChildNode::of::<Package>(|reading, node, errors| {
        let package = Package::read_spanned(node, errors);
        reading.written.packages.push(package);
    }),
];

impl KdlRead for DirectoryReading {
    fn read(reader: &mut Reader) -> Self {
        let path = reader.parsed_argument(&FOLDER).unwrap_or_default();
        let mut reading = Self {
            written: Directory {
                path,
                ..Directory::default()
            },
            meta: AddonMeta::read(reader),
            nested: Vec::new(),
        };
        reader.children_by(&mut reading, DIRECTORY_CHILDREN);

        reading
    }
}

impl DirectoryReading {
    pub(super) fn into_line(self) -> Line {
        Line::Directory {
            path: self.written.path,
            meta: self.meta,
        }
    }
}

impl Directory {
    pub fn is_empty(&self) -> bool {
        self.addons.is_empty() && self.packages.is_empty()
    }

    pub(crate) fn retain_installed_on(&mut self, target_side: Side) {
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

    pub(super) fn flattened(
        read: Spanned<DirectoryReading>,
        parent: &RelativePath,
        enclosing: &AddonMeta,
    ) -> Vec<Spanned<Directory>> {
        let DirectoryReading {
            written: mut directory,
            meta,
            nested,
        } = read.value;
        let meta = meta.or(enclosing);
        directory.path = parent.join(&directory.path);

        let nested: Vec<_> = nested
            .into_iter()
            .flat_map(|child| Self::flattened(child, &directory.path, &meta))
            .collect();
        directory.inherit(&meta);

        once(Spanned::new(directory, read.span))
            .filter(|directory| !directory.is_empty())
            .chain(nested)
            .collect()
    }
}
