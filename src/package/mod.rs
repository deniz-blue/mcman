use kdl::{KdlDocument, KdlNode};

use crate::{
    core::kdl::{push_child, push_children, reject_node, Errors, KdlRead, KdlWrite, Reader},
    package::{
        artifact::PackageArtifact,
        build::PackageBuild,
        source::{PackageFile, PackageSource},
    },
};

pub mod artifact;
pub mod build;
pub mod source;

const PACKAGE_NODES: &str = "git, download, object, build, artifact";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Package {
    Files(Vec<PackageFile>),
    Built(BuiltPackage),
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct BuiltPackage {
    pub sources: Vec<PackageSource>,
    pub build: Option<PackageBuild>,
    pub artifacts: Vec<PackageArtifact>,
}

impl Default for Package {
    fn default() -> Self {
        Self::Files(Vec::new())
    }
}

impl Package {
    pub fn identity(&self) -> String {
        kdl_hash(self.to_kdl("package"))
    }
}

impl KdlRead for Package {
    fn read(reader: &mut Reader) -> Self {
        let children = reader.children();
        let errors = reader.errors();
        let is_built = children
            .iter()
            .any(|child| matches!(child.name().value(), "build" | "artifact"));

        if is_built {
            Self::Built(read_built(children, errors))
        } else {
            Self::Files(read_files(children, errors))
        }
    }
}

impl KdlWrite for Package {
    fn write(&self, node: &mut KdlNode) {
        match self {
            Self::Files(files) => {
                for file in files {
                    push_child(node, file.to_kdl(file.node_name()));
                }
            }
            Self::Built(built) => {
                for source in &built.sources {
                    push_child(node, source.to_kdl(source.node_name()));
                }

                write_build_and_artifacts(node, built.build.as_ref(), &built.artifacts);
            }
        }
    }
}

fn read_built(children: &[KdlNode], errors: &mut Errors) -> BuiltPackage {
    let mut package = BuiltPackage::default();

    for child in children {
        match child.name().value() {
            "build" => read_build(&mut package.build, child, errors),
            "artifact" => package.artifacts.push(read_artifact(child, errors)),
            _ => match PackageSource::read(child, errors) {
                Some(source) => package.sources.push(source),
                None => reject_node(child, errors, PACKAGE_NODES),
            },
        }
    }

    package
}

fn read_files(children: &[KdlNode], errors: &mut Errors) -> Vec<PackageFile> {
    let mut files = Vec::new();

    for child in children {
        match child.name().value() {
            "git" => errors.push(
                child.span(),
                "a `git` checkout needs an `artifact` to pick files from it",
            ),
            _ => match PackageFile::read(child, errors) {
                Some(file) => files.push(file),
                None => reject_node(child, errors, PACKAGE_NODES),
            },
        }
    }

    files
}

pub(crate) fn kdl_hash(node: KdlNode) -> String {
    let mut document = KdlDocument::new();
    document.nodes_mut().push(node);
    document.autoformat();

    blake3::hash(document.to_string().as_bytes())
        .to_hex()
        .to_string()
}

pub(crate) fn read_build(slot: &mut Option<PackageBuild>, node: &KdlNode, errors: &mut Errors) {
    if slot.is_some() {
        errors.push(node.span(), "a package may only have one `build`");
    }

    *slot = Some(PackageBuild::read_node(node, errors));
}

pub(crate) fn read_artifact(node: &KdlNode, errors: &mut Errors) -> PackageArtifact {
    let artifact = PackageArtifact::read_node(node, errors);

    if artifact.to.is_none() && artifact.from.file_name().is_none() {
        errors.push(
            node.span(),
            "`artifact` needs a destination when its source has no file name",
        );
    }

    artifact
}

pub(crate) fn write_build_and_artifacts(
    node: &mut KdlNode,
    build: Option<&PackageBuild>,
    artifacts: &[PackageArtifact],
) {
    if let Some(build) = build {
        push_child(node, build.to_kdl("build"));
    }

    push_children(node, "artifact", artifacts);
}
