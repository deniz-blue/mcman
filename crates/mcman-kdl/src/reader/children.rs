use kdl::KdlNode;

use crate::{
    reader::child_nodes, reject_node, AskEntries, ChildDescription, Errors, KdlMaybeRead,
    KdlNamedNode, KdlRead, Reader,
};

pub struct ChildNode<P> {
    pub name: &'static str,
    pub meaning: &'static str,
    pub ask: AskEntries,
    pub read: fn(&mut P, &KdlNode, &mut Errors),
}

impl<P> ChildNode<P> {
    pub const fn of<C: KdlRead + KdlNamedNode>(read: fn(&mut P, &KdlNode, &mut Errors)) -> Self {
        Self {
            name: C::NODE_NAME,
            meaning: C::MEANING,
            ask: ask_read::<C>,
            read,
        }
    }

    pub const fn maybe<C: KdlMaybeRead + KdlNamedNode>(
        read: fn(&mut P, &KdlNode, &mut Errors),
    ) -> Self {
        Self {
            name: C::NODE_NAME,
            meaning: C::MEANING,
            ask: ask_maybe_read::<C>,
            read,
        }
    }

    fn description(&self) -> ChildDescription {
        ChildDescription {
            name: self.name,
            meaning: self.meaning,
            ask: self.ask,
        }
    }
}

impl Reader<'_, '_> {
    pub fn children_by<P>(&mut self, parent: &mut P, allowed: &[ChildNode<P>]) {
        self.children_read = true;
        self.note_children(allowed.iter().map(ChildNode::description));
        let names: Vec<&str> = allowed.iter().map(|child| child.name).collect();

        for node in child_nodes(self.node) {
            let name = node.name().value();
            if self.only_children.is_some_and(|only| !only.contains(&name)) {
                continue;
            }

            match allowed.iter().find(|child| child.name == name) {
                Some(child) => (child.read)(parent, node, self.errors),
                None => reject_node(node, self.errors, &names),
            }
        }
    }
}

fn ask_read<C: KdlRead>(reader: &mut Reader) {
    C::read(reader);
}

fn ask_maybe_read<C: KdlMaybeRead>(reader: &mut Reader) {
    C::read_with(reader);
}
