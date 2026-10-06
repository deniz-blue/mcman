use kdl::KdlNode;

use crate::{
    core::kdl::{push_child, push_children, Errors, KdlNamedNode, KdlRead},
    package::{artifact::PackageArtifact, build::PackageBuild},
};

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct BuildRecipe {
    pub build: Option<PackageBuild>,
    pub artifacts: Vec<PackageArtifact>,
}

impl BuildRecipe {
    pub(crate) fn read_child(&mut self, child: &KdlNode, errors: &mut Errors) -> bool {
        match child.name().value() {
            PackageBuild::NODE_NAME => self.read_build(child, errors),
            PackageArtifact::NODE_NAME => self
                .artifacts
                .push(PackageArtifact::read_node(child, errors)),
            _ => return false,
        }

        true
    }

    pub(crate) fn write(&self, node: &mut KdlNode) {
        if let Some(build) = &self.build {
            push_child(node, build.to_named_kdl());
        }

        push_children(node, PackageArtifact::NODE_NAME, &self.artifacts);
    }

    fn read_build(&mut self, node: &KdlNode, errors: &mut Errors) {
        if self.build.is_some() {
            errors.push(node.span(), "a package may only have one `build`");
        }

        self.build = Some(PackageBuild::read_node(node, errors));
    }
}
