use std::fmt::Display;

use mcman_kdl::KdlNamedNode;

use crate::{
    addons::Addon,
    manifest::{Include, Package},
    platform::Platform,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryNodeKind {
    Platform,
    Use,
    Include,
    Package,
}

impl EntryNodeKind {
    const ALL: [Self; 4] = [Self::Platform, Self::Use, Self::Include, Self::Package];

    pub fn from_node_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.node_name() == name)
    }

    pub const fn node_name(self) -> &'static str {
        match self {
            Self::Platform => Platform::NODE_NAME,
            Self::Use => Addon::NODE_NAME,
            Self::Include => Include::NODE_NAME,
            Self::Package => Package::NODE_NAME,
        }
    }

    pub fn label(self, entry: &impl Display) -> String {
        format!("{} {entry}", self.node_name())
    }
}
