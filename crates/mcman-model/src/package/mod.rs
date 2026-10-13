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
        local::{LocalFile, LocalFiles},
        recipe::BuildRecipe,
        source::{download::Download, git::Git, BuildInput},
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
    LocalFiles::FOLDER_NODE,
    LocalFile::NODE_NAME,
    PackageBuild::NODE_NAME,
    PackageArtifact::NODE_NAME,
];

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ResolvedPackage {
    pub source: FileSource,
    pub meta: AddonMeta,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileSource {
    Downloads(Vec<Download>),
    Build(WorkspaceBuild),
    ArchiveEntries(Vec<ExtractedFile>),
    LocalFiles(LocalFiles),
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct WorkspaceBuild {
    pub inputs: Vec<BuildInput>,
    pub recipe: BuildRecipe,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ResolvedPackageHash(pub blake3::Hash);

impl Default for FileSource {
    fn default() -> Self {
        Self::Downloads(Vec::new())
    }
}

impl ResolvedPackage {
    pub fn id(&self) -> ResolvedPackageHash {
        ResolvedPackageHash(kdl_hash(self.source.to_kdl(Self::NODE_NAME)))
    }
}

impl KdlNamedNode for ResolvedPackage {
    const NODE_NAME: &'static str = "package";
}

impl From<FileSource> for ResolvedPackage {
    fn from(source: FileSource) -> Self {
        Self {
            source,
            meta: AddonMeta::default(),
        }
    }
}

impl From<Download> for ResolvedPackage {
    fn from(download: Download) -> Self {
        FileSource::Downloads(vec![download]).into()
    }
}

impl KdlRead for ResolvedPackage {
    fn read(reader: &mut Reader) -> Self {
        Self {
            meta: AddonMeta::read(reader),
            source: FileSource::read(reader),
        }
    }
}

impl KdlWrite for ResolvedPackage {
    fn write(&self, node: &mut KdlNode) {
        self.meta.write(node);
        self.source.write(node);
    }
}

impl KdlRead for FileSource {
    fn read(reader: &mut Reader) -> Self {
        let children: Vec<&KdlNode> = reader.children().iter().collect();
        Self::read_children(&children, reader.errors())
    }
}

impl FileSource {
    pub(crate) fn read_children(children: &[&KdlNode], errors: &mut Errors) -> Self {
        let is_built = children.iter().any(|child| {
            matches!(
                child.name().value(),
                PackageBuild::NODE_NAME | PackageArtifact::NODE_NAME | Git::NODE_NAME
            )
        });

        let is_extracted = children
            .iter()
            .any(|child| child.name().value() == ExtractedFile::NODE_NAME);

        let is_local = children.iter().any(|child| {
            matches!(
                child.name().value(),
                LocalFile::NODE_NAME | LocalFiles::FOLDER_NODE
            )
        });

        if is_built {
            Self::Build(read_built(children, errors))
        } else if is_extracted {
            Self::ArchiveEntries(read_extracted(children, errors))
        } else if is_local {
            Self::LocalFiles(LocalFiles::read_children(children, errors))
        } else {
            Self::Downloads(read_downloads(children, errors))
        }
    }
}

impl KdlWrite for FileSource {
    fn write(&self, node: &mut KdlNode) {
        match self {
            Self::Downloads(downloads) => push_children(node, Download::NODE_NAME, downloads),
            Self::Build(built) => {
                for input in &built.inputs {
                    push_child(node, input.to_kdl(input.node_name()));
                }

                built.recipe.write(node);
            }
            Self::ArchiveEntries(files) => push_children(node, ExtractedFile::NODE_NAME, files),
            Self::LocalFiles(local) => local.write(node),
        }
    }
}

fn read_built(children: &[&KdlNode], errors: &mut Errors) -> WorkspaceBuild {
    let mut package = WorkspaceBuild::default();

    for child in children {
        if package.recipe.read_child(child, errors) {
            continue;
        }

        match BuildInput::read(child, errors) {
            Some(input) => package.inputs.push(input),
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

pub(crate) fn kdl_hash(node: KdlNode) -> blake3::Hash {
    let mut document = KdlDocument::new();
    document.nodes_mut().push(node);
    document.autoformat();

    blake3::hash(document.to_string().as_bytes())
}
