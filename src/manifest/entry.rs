use std::fmt::Display;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    Platform,
    Runtime,
    Use,
    Include,
    Package,
}

impl EntryKind {
    const ALL: [Self; 5] = [
        Self::Platform,
        Self::Runtime,
        Self::Use,
        Self::Include,
        Self::Package,
    ];

    pub fn from_node_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.node_name() == name)
    }

    pub const fn node_name(self) -> &'static str {
        match self {
            Self::Platform => "platform",
            Self::Runtime => "runtime",
            Self::Use => "use",
            Self::Include => "include",
            Self::Package => "package",
        }
    }

    pub fn label(self, entry: &impl Display) -> String {
        format!("{} {entry}", self.node_name())
    }
}
