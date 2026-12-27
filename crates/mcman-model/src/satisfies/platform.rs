use crate::{
    platform::Platform,
    satisfies::{is_none_or_eq, unless_latest, Satisfies},
};

impl Satisfies for Platform {
    fn satisfies(&self, request: &Self) -> bool {
        self.kind == request.kind
            && is_none_or_eq(unless_latest(&request.version), self.version.as_ref())
            && is_none_or_eq(unless_latest(&request.build), self.build.as_ref())
    }
}
