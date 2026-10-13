use std::mem;

use mcman_io::checksum::Checksums;

use crate::manifest::Include;

mod addon;
mod platform;

pub const LATEST: &str = "latest";

pub trait Satisfies {
    fn satisfies(&self, request: &Self) -> bool;
}

impl Satisfies for Include {
    fn satisfies(&self, request: &Self) -> bool {
        mem::discriminant(self) == mem::discriminant(request)
            && self.location() == request.location()
            && request.checksums().is_none_or(|requested| {
                self.checksums()
                    .is_some_and(|pinned| pinned.satisfies(requested))
            })
    }
}

impl Satisfies for Checksums {
    fn satisfies(&self, request: &Self) -> bool {
        request.iter().all(|(algorithm, digest)| {
            self.get(algorithm)
                .is_some_and(|pinned| pinned.eq_ignore_ascii_case(digest))
        })
    }
}

fn is_none_or_eq<T: PartialEq + ?Sized>(request: Option<&T>, pinned: Option<&T>) -> bool {
    request.is_none_or(|request| pinned == Some(request))
}

fn unless_latest(version: &Option<String>) -> Option<&String> {
    version.as_ref().filter(|version| *version != LATEST)
}
