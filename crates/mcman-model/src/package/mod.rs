use kdl::{KdlDocument, KdlNode};
use mcman_kdl::{
    push_child, push_children, reject_node, Errors, KdlNamedNode, KdlRead, KdlWrite, Reader,
};

use crate::{
    addons::AddonMeta,
    package::{
        artifact::PackageArtifact,
        build::PackageBuild,
        extracted::ExtractedFile,
        local::LocalFile,
        recipe::BuildRecipe,
        source::{download::Download, git::Git, PackageSource},
    },
};

pub mod artifact;
pub mod build;
pub mod extracted;
pub mod local;
pub mod recipe;
pub mod source;

const PACKAGE_NODES: &[&str] = &[
    Git::NODE_NAME,
    Download::NODE_NAME,
    ExtractedFile::NODE_NAME,
    LocalFile::NODE_NAME,
    PackageBuild::NODE_NAME,
    PackageArtifact::NODE_NAME,
];

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Package {
    pub contents: PackageContents,
    pub meta: AddonMeta,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PackageContents {
    Downloads(Vec<Download>),
    Built(BuiltPackage),
    Extracted(Vec<ExtractedFile>),
    Local(Vec<LocalFile>),
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct BuiltPackage {
    pub sources: Vec<PackageSource>,
    pub recipe: BuildRecipe,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PackageId(pub blake3::Hash);

impl Default for PackageContents {
    fn default() -> Self {
        Self::Downloads(Vec::new())
    }
}

impl Package {
    pub fn id(&self) -> PackageId {
        PackageId(kdl_hash(self.contents.to_kdl(Self::NODE_NAME)))
    }
}

impl KdlNamedNode for Package {
    const NODE_NAME: &'static str = "package";
}

impl From<PackageContents> for Package {
    fn from(contents: PackageContents) -> Self {
        Self {
            contents,
            meta: AddonMeta::default(),
        }
    }
}

impl From<Download> for Package {
    fn from(download: Download) -> Self {
        PackageContents::Downloads(vec![download]).into()
    }
}

impl KdlRead for Package {
    fn read(reader: &mut Reader) -> Self {
        Self {
            meta: AddonMeta::read(reader),
            contents: PackageContents::read(reader),
        }
    }
}

impl KdlWrite for Package {
    fn write(&self, node: &mut KdlNode) {
        self.meta.write(node);
        self.contents.write(node);
    }
}

impl KdlRead for PackageContents {
    fn read(reader: &mut Reader) -> Self {
        let children: Vec<&KdlNode> = reader.children().iter().collect();
        Self::read_children(&children, reader.errors())
    }
}

impl PackageContents {
    pub(crate) fn read_children(children: &[&KdlNode], errors: &mut Errors) -> Self {
        let is_built = children.iter().any(|child| {
            matches!(
                child.name().value(),
                PackageBuild::NODE_NAME | PackageArtifact::NODE_NAME
            )
        });

        let is_extracted = children
            .iter()
            .any(|child| child.name().value() == ExtractedFile::NODE_NAME);

        let is_local = children
            .iter()
            .any(|child| child.name().value() == LocalFile::NODE_NAME);

        if is_built {
            Self::Built(read_built(children, errors))
        } else if is_extracted {
            Self::Extracted(read_extracted(children, errors))
        } else if is_local {
            Self::Local(read_local(children, errors))
        } else {
            Self::Downloads(read_downloads(children, errors))
        }
    }
}

impl KdlWrite for PackageContents {
    fn write(&self, node: &mut KdlNode) {
        match self {
            Self::Downloads(downloads) => push_children(node, Download::NODE_NAME, downloads),
            Self::Built(built) => {
                for source in &built.sources {
                    push_child(node, source.to_kdl(source.node_name()));
                }

                built.recipe.write(node);
            }
            Self::Extracted(files) => push_children(node, ExtractedFile::NODE_NAME, files),
            Self::Local(files) => push_children(node, LocalFile::NODE_NAME, files),
        }
    }
}

fn read_built(children: &[&KdlNode], errors: &mut Errors) -> BuiltPackage {
    let mut package = BuiltPackage::default();

    for child in children {
        if package.recipe.read_child(child, errors) {
            continue;
        }

        match PackageSource::read(child, errors) {
            Some(source) => package.sources.push(source),
            None => reject_node(child, errors, PACKAGE_NODES),
        }
    }

    package
}

fn read_downloads(children: &[&KdlNode], errors: &mut Errors) -> Vec<Download> {
    let mut downloads = Vec::new();

    for child in children {
        match child.name().value() {
            Download::NODE_NAME => downloads.push(Download::read_node(child, errors)),
            Git::NODE_NAME => errors.push(
                child.span(),
                "a `git` checkout needs an `artifact` to pick files from it",
            ),
            _ => reject_node(child, errors, PACKAGE_NODES),
        }
    }

    downloads
}

fn read_extracted(children: &[&KdlNode], errors: &mut Errors) -> Vec<ExtractedFile> {
    children
        .iter()
        .filter_map(|child| match child.name().value() {
            ExtractedFile::NODE_NAME => Some(ExtractedFile::read_node(child, errors)),
            _ => {
                errors.push(
                    child.span(),
                    "a package with `extract` takes nothing but `extract`",
                );
                None
            }
        })
        .collect()
}

fn read_local(children: &[&KdlNode], errors: &mut Errors) -> Vec<LocalFile> {
    children
        .iter()
        .filter_map(|child| match child.name().value() {
            LocalFile::NODE_NAME => Some(LocalFile::read_node(child, errors)),
            _ => {
                errors.push(
                    child.span(),
                    "a package with `file` takes nothing but `file`",
                );
                None
            }
        })
        .collect()
}

pub(crate) fn kdl_hash(node: KdlNode) -> blake3::Hash {
    let mut document = KdlDocument::new();
    document.nodes_mut().push(node);
    document.autoformat();

    blake3::hash(document.to_string().as_bytes())
}
