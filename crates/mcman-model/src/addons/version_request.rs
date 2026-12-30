use crate::{addons::channel::Channel, satisfies::exact_version, satisfies::LATEST};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VersionRequest<'a> {
    Latest(Channel),
    Exact(&'a str),
}

impl<'a> VersionRequest<'a> {
    pub fn of(version: Option<&'a str>, channel: Option<Channel>) -> Self {
        exact_version(version)
            .map_or_else(|| Self::Latest(channel.unwrap_or_default()), Self::Exact)
    }

    pub fn label(self) -> &'a str {
        match self {
            Self::Latest(Channel::Release) => LATEST,
            Self::Latest(channel) => channel.name(),
            Self::Exact(version) => version,
        }
    }
}
