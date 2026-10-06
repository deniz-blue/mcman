use kdl::KdlNode;

use crate::{
    core::kdl::{
        push_child, reject_node, KdlMaybeRead, KdlNamedNode, KdlRead, KdlWrite, Reader, Spanned,
    },
    manifest::{EntryKind, PackageInput},
    package::{artifact::PackageArtifact, build::PackageBuild, kdl_hash, recipe::BuildRecipe},
};

const DECLARATION_NODES: &[&str] = &[
    EntryKind::Use.node_name(),
    PackageBuild::NODE_NAME,
    PackageArtifact::NODE_NAME,
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageDeclaration {
    pub name: String,
    pub inputs: Vec<Spanned<PackageInput>>,
    pub recipe: BuildRecipe,
}

impl PackageDeclaration {
    pub fn content_hash(&self) -> String {
        kdl_hash(self.to_kdl(EntryKind::Package.node_name()))
            .to_hex()
            .to_string()
    }
}

impl KdlRead for PackageDeclaration {
    fn read(reader: &mut Reader) -> Self {
        let name = reader.required_argument("package name");
        reader.required_children("package must have children");
        let children = reader.children();
        let span = reader.span();
        let errors = reader.errors();

        let mut declaration = Self {
            name,
            inputs: Vec::new(),
            recipe: BuildRecipe::default(),
        };

        for child in children {
            if declaration.recipe.read_child(child, errors) {
                continue;
            }

            match EntryKind::from_node_name(child.name().value()) {
                Some(EntryKind::Use) => declaration
                    .inputs
                    .extend(PackageInput::read_spanned(child, errors)),
                _ => reject_node(child, errors, DECLARATION_NODES),
            }
        }

        if declaration.recipe.build.is_some() && declaration.recipe.artifacts.is_empty() {
            errors.push(span, "a package with a `build` needs an `artifact` to keep");
        }

        declaration
    }
}

impl KdlWrite for PackageDeclaration {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.name.as_str());

        for input in &self.inputs {
            push_child(node, input.value.to_kdl(EntryKind::Use.node_name()));
        }

        self.recipe.write(node);
    }
}
