use crate::manifest::Include;

mod addon;
mod platform;

pub const LATEST: &str = "latest";

pub trait Satisfies {
    fn satisfies(&self, request: &Self) -> bool;
}

impl Satisfies for Include {
    fn satisfies(&self, request: &Self) -> bool {
        self == request
    }
}

fn is_none_or_eq<T: PartialEq + ?Sized>(request: Option<&T>, pinned: Option<&T>) -> bool {
    request.is_none_or(|request| pinned == Some(request))
}

fn unless_latest(version: &Option<String>) -> Option<&String> {
    version.as_ref().filter(|version| *version != LATEST)
}
