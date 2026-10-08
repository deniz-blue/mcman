use crate::{addons::Addon, manifest::Include, resolve::LATEST};

pub trait Satisfies {
    fn satisfies(&self, request: &Self) -> bool;
}

impl Satisfies for Include {
    fn satisfies(&self, request: &Self) -> bool {
        self == request
    }
}

impl Satisfies for Addon {
    fn satisfies(&self, request: &Self) -> bool {
        match (self, request) {
            (Self::Modrinth(pinned), Self::Modrinth(request)) => pinned.satisfies(request),
            (Self::Download(pinned), Self::Download(request)) => pinned.satisfies(request),
            (Self::Jenkins(pinned), Self::Jenkins(request)) => pinned.satisfies(request),
            (Self::Spigot(pinned), Self::Spigot(request)) => pinned.satisfies(request),
            _ => false,
        }
    }
}

pub(super) fn is_none_or_eq<T: PartialEq>(request: Option<&T>, pinned: Option<&T>) -> bool {
    request.is_none_or(|request| pinned == Some(request))
}

pub(super) fn unless_latest(version: &Option<String>) -> Option<&String> {
    version.as_ref().filter(|version| *version != LATEST)
}
