use std::fmt;

use mcman_model::addons::AddonMeta;
use mcman_types::Side;
use miette::SourceSpan;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
}

impl Severity {
    pub fn name(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestEntry {
    pub name: String,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub severity: Severity,
    pub problem: Problem,
    pub fix: Option<Fix>,
    pub manifest_entries: Vec<ManifestEntry>,
}

impl Finding {
    pub(crate) fn absorb(&mut self, other: &Finding) -> bool {
        let manifest_entries = &mut self.manifest_entries;

        match (&mut self.problem, &other.problem) {
            (
                Problem::MissingDependency {
                    id,
                    needed_by,
                    versions,
                },
                Problem::MissingDependency {
                    id: other_id,
                    needed_by: others,
                    versions: other_versions,
                },
            ) if id == other_id => {
                let new: Vec<String> = others
                    .iter()
                    .filter(|name| !needed_by.contains(name))
                    .cloned()
                    .collect();
                needed_by.extend(new);
                for entry in &other.manifest_entries {
                    if !manifest_entries.contains(entry) {
                        manifest_entries.push(entry.clone());
                    }
                }
                if versions != other_versions {
                    *versions = None;
                }

                true
            }
            _ => self == other,
        }
    }
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.problem)?;
        match &self.fix {
            Some(fix) => write!(f, " ({fix})"),
            None => Ok(()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    MissingDependency {
        id: String,
        needed_by: Vec<String>,
        versions: Option<String>,
    },
    WrongVersion {
        id: String,
        needed_by: String,
        versions: String,
        found: Vec<String>,
        is_optional: bool,
    },
    WrongPlatformVersion {
        platform: &'static str,
        needed_by: String,
        versions: String,
        found: String,
    },
    Incompatible {
        declared_by: String,
        with: String,
        version: String,
    },
    Conflicting {
        declared_by: String,
        with: String,
        version: String,
    },
    SameModTwice {
        id: String,
        files: Vec<String>,
        loads: Option<String>,
        is_refused: bool,
    },
    MadeForAnotherLoader {
        file: String,
        made_for: Vec<&'static str>,
        loader: &'static str,
    },
    OnlyForOneSide {
        name: String,
        side: Side,
    },
    Unreadable {
        file: String,
        reason: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fix {
    Update {
        entry: String,
    },
    SetSide {
        entry: String,
        side: Side,
    },
    LeftOutBySide {
        entry: String,
        side: Side,
    },
    OnlyInOtherTargets {
        entry: String,
        targets: Vec<String>,
    },
    ThereForAnotherLoader {
        file: String,
        made_for: &'static str,
    },
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingDependency {
                id,
                needed_by,
                versions,
            } => {
                let needs = match needed_by.len() {
                    1 => "needs",
                    _ => "need",
                };
                write!(f, "{} {needs} {id}", listed_briefly(needed_by))?;
                if let Some(versions) = versions {
                    write!(f, " {versions}")?;
                }
                f.write_str(", which is missing")
            }
            Self::WrongVersion {
                id,
                needed_by,
                versions,
                found,
                is_optional,
            } => {
                let needs = if *is_optional {
                    "only works with"
                } else {
                    "needs"
                };
                let found = listed(found);
                write!(
                    f,
                    "{needed_by} {needs} {id} {versions}, but {found} is there"
                )
            }
            Self::WrongPlatformVersion {
                platform,
                needed_by,
                versions,
                found,
            } => write!(
                f,
                "{needed_by} needs {platform} {versions}, but this is {found}"
            ),
            Self::Incompatible {
                declared_by,
                with,
                version,
            } => write!(f, "{declared_by} does not work with {with} {version}"),
            Self::Conflicting {
                declared_by,
                with,
                version,
            } => write!(f, "{declared_by} may have problems with {with} {version}"),
            Self::SameModTwice {
                id,
                files,
                loads,
                is_refused,
            } => {
                write!(f, "{id} is there twice: {}", listed(files))?;
                match loads {
                    Some(loads) => write!(f, ", only {loads} loads"),
                    None if *is_refused => Ok(()),
                    None => f.write_str(", only one of them loads"),
                }
            }
            Self::MadeForAnotherLoader {
                file,
                made_for,
                loader,
            } => write!(
                f,
                "{file} is made for {}, so {loader} does not load it",
                listed(made_for)
            ),
            Self::OnlyForOneSide { name, side } => {
                let side = match side {
                    Side::Server => "a server",
                    _ => "a client",
                };
                write!(f, "{name} only works on {side}")
            }
            Self::Unreadable { file, reason } => {
                write!(f, "{file} was not fully checked, {reason}")
            }
        }
    }
}

impl fmt::Display for Fix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Update { entry } => write!(f, "try `mcman update {entry}`"),
            Self::SetSide { entry, side } => {
                write!(f, "add `{}={side}` to {entry}", AddonMeta::SIDE_PROPERTY)
            }
            Self::LeftOutBySide { entry, side } => {
                write!(
                    f,
                    "{entry} has it, but is set to `{}={side}`",
                    AddonMeta::SIDE_PROPERTY
                )
            }
            Self::OnlyInOtherTargets { entry, targets } => {
                write!(f, "{entry} has it, but only in {}", listed(targets))
            }
            Self::ThereForAnotherLoader { file, made_for } => {
                write!(f, "{file} has it, but is made for {made_for}")
            }
        }
    }
}

fn listed_briefly(names: &[String]) -> String {
    match names {
        [first, second, third, rest @ ..] if rest.len() > 1 => {
            format!("{first}, {second}, {third} and {} others", rest.len())
        }
        _ => listed(names),
    }
}

fn listed(names: &[impl AsRef<str>]) -> String {
    let names: Vec<&str> = names.iter().map(AsRef::as_ref).collect();

    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => names.concat(),
    }
}
