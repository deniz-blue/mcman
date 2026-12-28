use std::fmt;

use mcman_model::addons::AddonMeta;
use mcman_types::Side;
use miette::SourceSpan;
use thiserror::Error;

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

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum Problem {
    #[error(
        "{} {} {id}{}, which is missing",
        listed_briefly(.needed_by),
        need_or_needs(.needed_by),
        after_a_space(.versions)
    )]
    MissingDependency {
        id: String,
        needed_by: Vec<String>,
        versions: Option<String>,
    },
    #[error(
        "{needed_by} {} {id} {versions}, but {} is there",
        how_it_needs(*.is_optional),
        listed(.found)
    )]
    WrongVersion {
        id: String,
        needed_by: String,
        versions: String,
        found: Vec<String>,
        is_optional: bool,
    },
    #[error("{needed_by} needs {platform} {versions}, but this is {found}")]
    WrongPlatformVersion {
        platform: &'static str,
        needed_by: String,
        versions: String,
        found: String,
    },
    #[error("{declared_by} does not work with {with} {version}")]
    Incompatible {
        declared_by: String,
        with: String,
        version: String,
    },
    #[error("{declared_by} may have problems with {with} {version}")]
    Conflicting {
        declared_by: String,
        with: String,
        version: String,
    },
    #[error("{id} is there twice: {}{}", listed(.files), which_loads(.loads.as_deref(), *.is_refused))]
    SameModTwice {
        id: String,
        files: Vec<String>,
        loads: Option<String>,
        is_refused: bool,
    },
    #[error("{file} is made for {}, so {loader} does not load it", listed(.made_for))]
    MadeForAnotherLoader {
        file: String,
        made_for: Vec<&'static str>,
        loader: &'static str,
    },
    #[error("{name} only works on {}", one_of_the_side(*.side))]
    OnlyForOneSide { name: String, side: Side },
    #[error("{file} was not fully checked, {reason}")]
    Unreadable { file: String, reason: String },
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

fn need_or_needs(needed_by: &[String]) -> &'static str {
    match needed_by.len() {
        1 => "needs",
        _ => "need",
    }
}

fn how_it_needs(is_optional: bool) -> &'static str {
    if is_optional {
        "only works with"
    } else {
        "needs"
    }
}

fn after_a_space(versions: &Option<String>) -> String {
    versions
        .as_ref()
        .map(|versions| format!(" {versions}"))
        .unwrap_or_default()
}

fn which_loads(loads: Option<&str>, is_refused: bool) -> String {
    match loads {
        Some(loads) => format!(", only {loads} loads"),
        None if is_refused => String::new(),
        None => ", only one of them loads".to_owned(),
    }
}

fn one_of_the_side(side: Side) -> &'static str {
    match side {
        Side::Server => "a server",
        _ => "a client",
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
