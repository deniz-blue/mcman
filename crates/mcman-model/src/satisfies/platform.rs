use crate::{
    platform::Platform,
    satisfies::{exact_version, is_none_or_eq, Satisfies},
};

impl Satisfies for Platform {
    fn satisfies(&self, request: &Self) -> bool {
        self.kind == request.kind
            && is_none_or_eq(
                exact_version(request.version.as_deref()),
                self.version.as_deref(),
            )
            && is_none_or_eq(
                exact_version(request.build.as_deref()),
                self.build.as_deref(),
            )
    }
}
