use std::mem;

use glob::Pattern;
use mcman_io::checksum::Checksums;

use crate::manifest::{Include, IncludedFrom, IncludedPack};

mod addon;
mod platform;

pub const LATEST: &str = "latest";

pub trait Satisfies {
    fn satisfies(&self, request: &Self) -> bool;
}

impl Satisfies for Include {
    fn satisfies(&self, request: &Self) -> bool {
        mem::discriminant(self) == mem::discriminant(request)
            && self.pack().satisfies(request.pack())
    }
}

impl Satisfies for IncludedPack {
    fn satisfies(&self, request: &Self) -> bool {
        self.from.satisfies(&request.from)
            && self.excludes == request.excludes
            && request.checksums.as_ref().is_none_or(|requested| {
                self.checksums
                    .as_ref()
                    .is_some_and(|pinned| pinned.satisfies(requested))
            })
    }
}

impl Satisfies for IncludedFrom {
    fn satisfies(&self, request: &Self) -> bool {
        match (self, request) {
            (Self::Location(pinned), Self::Location(requested)) => pinned == requested,
            (Self::Use(pinned), Self::Use(requested)) => pinned.satisfies(requested),
            _ => false,
        }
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

pub(crate) fn is_none_or_eq<T: PartialEq + ?Sized>(
    request: Option<&T>,
    pinned: Option<&T>,
) -> bool {
    request.is_none_or(|request| pinned == Some(request))
}

pub(crate) fn is_none_or_match(pattern: Option<&str>, name: Option<&str>) -> bool {
    pattern.is_none_or(|pattern| {
        name.is_some_and(|name| Pattern::new(pattern).is_ok_and(|glob| glob.matches(name)))
    })
}

pub fn exact_version(written: Option<&str>) -> Option<&str> {
    written.filter(|version| *version != LATEST)
}
