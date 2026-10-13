use std::collections::HashSet;

use std::fmt::Display;

use mcman_kdl::Spanned;

use crate::manifest::{Group, Manifest, Target};

mod error;
mod scope;

pub use error::FlattenError;
pub use scope::Scope;

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct FlatManifest {
    pub targets: Vec<FlatTarget>,
    pub warnings: Vec<FlattenWarning>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlatTarget {
    pub target: Spanned<Target>,
    pub scope: Scope,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FlattenWarning {
    GroupWithoutTarget { label: Option<String> },
}

impl Display for FlattenWarning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::GroupWithoutTarget { label: Some(label) } => {
                write!(f, "group `{label}` reaches no target")
            }
            Self::GroupWithoutTarget { label: None } => {
                f.write_str("the manifest declares no targets")
            }
        }
    }
}

pub fn from_manifest(manifest: &Manifest) -> Result<FlatManifest, FlattenError> {
    let mut flat = FlatManifest::default();
    flatten_group(&manifest.root, &Scope::default(), &mut flat)?;

    let mut names = HashSet::new();
    for target in flat.targets.iter().map(|entry| &entry.target) {
        if !names.insert(&target.name) {
            return Err(FlattenError::DuplicateTarget {
                name: target.name.clone(),
                at: target.span,
            });
        }
    }

    Ok(flat)
}

fn flatten_group(
    group: &Group,
    inherited: &Scope,
    flat: &mut FlatManifest,
) -> Result<(), FlattenError> {
    let mut scope = inherited.clone();
    scope.extend(group)?;

    let targets_before = flat.targets.len();

    if !group.targets.is_empty() {
        scope.check_required_platforms()?;
    }

    flat.targets
        .extend(group.targets.iter().map(|target| FlatTarget {
            target: target.clone(),
            scope: scope.installed_on(target.kind.side()),
        }));

    for subgroup in &group.subgroups {
        flatten_group(subgroup, &scope, flat)?;
    }

    if flat.targets.len() == targets_before {
        flat.warnings.push(FlattenWarning::GroupWithoutTarget {
            label: group.label.clone(),
        });
    }

    Ok(())
}
