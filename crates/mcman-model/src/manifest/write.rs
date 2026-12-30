use std::{fmt, iter::once};

use mcman_kdl::{push_child, KdlNamedNode, KdlNode, KdlWrite};
use mcman_types::Side;

use crate::{
    addons::AddonMeta,
    manifest::{Directory, Group, Manifest},
};

struct NodeSection(Vec<KdlNode>);

impl KdlWrite for NodeSection {
    fn write(&self, node: &mut KdlNode) {
        for child in &self.0 {
            push_child(node, child.clone());
        }
    }
}

impl NodeSection {
    fn of_side(side: Side, directories: &[&Directory]) -> Self {
        let inside: Vec<KdlNode> = directories
            .iter()
            .filter(|directory| directory.shared_side() == Some(side))
            .flat_map(|directory| directory.without_sides().nodes_in_parent())
            .collect();
        if inside.is_empty() {
            return Self(Vec::new());
        }
        let mut wrapper = KdlNode::new(Directory::NODE_NAME);
        wrapper.push(".");
        AddonMeta {
            side: Some(side),
            ..AddonMeta::default()
        }
        .write(&mut wrapper);
        for node in inside {
            push_child(&mut wrapper, node);
        }

        Self(vec![wrapper])
    }
}

impl Group {
    fn sections(&self) -> impl Iterator<Item = NodeSection> {
        let Self {
            label: _,
            platforms,
            includes,
            directories,
            targets,
            subgroups,
            meta: _,
        } = self;
        let directories: Vec<&Directory> = directories
            .iter()
            .map(|directory| &directory.value)
            .filter(|directory| !directory.is_empty())
            .collect();
        let platforms = platforms
            .iter()
            .map(|platform| platform.value.to_named_kdl());
        let includes = includes.iter().map(|include| include.value.to_named_kdl());
        let unlifted = directories
            .iter()
            .filter(|directory| directory.shared_side().is_none())
            .flat_map(|directory| directory.nodes_in_parent());
        let subgroups = subgroups.iter().map(|group| group.value.to_named_kdl());
        let targets = targets.iter().map(|target| target.value.to_named_kdl());

        [
            NodeSection(platforms.collect()),
            NodeSection(includes.collect()),
            NodeSection(unlifted.collect()),
        ]
        .into_iter()
        .chain(
            [Side::Both, Side::Client, Side::Server]
                .map(|side| NodeSection::of_side(side, &directories)),
        )
        .chain([
            NodeSection(subgroups.collect()),
            NodeSection(targets.collect()),
        ])
        .filter(|section| !section.0.is_empty())
    }
}

impl KdlWrite for Group {
    fn write(&self, node: &mut KdlNode) {
        if let Some(label) = &self.label {
            node.push(label.as_str());
        }
        if !self.meta.is_empty() {
            push_child(node, self.meta.to_manifest_kdl());
        }
        for section in self.sections() {
            section.write(node);
        }
    }
}

impl fmt::Display for Manifest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let meta = NodeSection(vec![self.root.meta.to_manifest_kdl()]);
        let sections: Vec<String> = once(meta)
            .chain(self.root.sections())
            .map(|section| section.to_kdl_str())
            .collect();

        f.write_str(&sections.join("\n"))
    }
}
