use crate::satisfies::LATEST;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VersionRequest<'a> {
    Release,
    Beta,
    Alpha,
    Exact(&'a str),
}

impl<'a> VersionRequest<'a> {
    pub fn of(version: Option<&'a str>) -> Self {
        match version {
            None | Some(LATEST) => Self::Release,
            Some("beta") => Self::Beta,
            Some("alpha") => Self::Alpha,
            Some(version) => Self::Exact(version),
        }
    }

    pub fn exact(self) -> Option<&'a str> {
        match self {
            Self::Exact(version) => Some(version),
            Self::Release | Self::Beta | Self::Alpha => None,
        }
    }
}
