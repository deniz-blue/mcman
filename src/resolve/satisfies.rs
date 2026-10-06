use kdl::{KdlEntry, KdlNode, KdlValue};

use crate::{
    addons::Addon, core::kdl::KdlWrite, manifest::Include, platform::Platform, resolve::LATEST,
};

pub trait Satisfies: KdlWrite + Sized {
    fn satisfies(&self, request: &Self) -> bool {
        satisfies_as_written(self, request)
    }
}

impl Satisfies for Platform {}

impl Satisfies for Include {}

impl Satisfies for Addon {
    fn satisfies(&self, request: &Self) -> bool {
        match (self, request) {
            (Self::Modrinth(pinned), Self::Modrinth(request)) => pinned.satisfies(request),
            (Self::Jenkins(pinned), Self::Jenkins(request)) => pinned.satisfies(request),
            _ => satisfies_as_written(self, request),
        }
    }
}

pub(super) fn satisfies_as_written<T: KdlWrite>(pinned: &T, request: &T) -> bool {
    let pinned = pinned.to_kdl("");
    let request = request.to_kdl("");

    arguments(&pinned).eq(arguments(&request))
        && properties(&request).all(|(name, value)| {
            value.as_string() == Some(LATEST) || pinned.get(name) == Some(value)
        })
}

fn arguments(node: &KdlNode) -> impl Iterator<Item = &KdlValue> {
    node.entries()
        .iter()
        .filter(|entry| entry.name().is_none())
        .map(KdlEntry::value)
}

fn properties(node: &KdlNode) -> impl Iterator<Item = (&str, &KdlValue)> {
    node.entries()
        .iter()
        .filter_map(|entry| Some((entry.name()?.value(), entry.value())))
}
