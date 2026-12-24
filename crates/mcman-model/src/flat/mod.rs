use std::collections::HashSet;

use std::fmt::Display;

use mcman_kdl::Spanned;
use miette::SourceSpan;

use crate::{
    manifest::{Group, Manifest, Target, TargetType},
    platform::Platform,
};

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
    GroupWithoutTarget {
        label: Option<String>,
        at: SourceSpan,
    },
    PackWithoutMinecraft {
        target: String,
        kind: TargetType,
        at: SourceSpan,
    },
}

impl FlattenWarning {
    pub fn span(&self) -> SourceSpan {
        match self {
            Self::GroupWithoutTarget { at, .. } | Self::PackWithoutMinecraft { at, .. } => *at,
        }
    }
}

impl FlatTarget {
    fn missing_minecraft_warning(&self) -> Option<FlattenWarning> {
        let kind = self.target.value.kind;
        let is_pack = matches!(
            kind,
            TargetType::Packwiz { .. } | TargetType::Mrpack | TargetType::CurseForge
        );
        let has_minecraft = self
            .scope
            .platforms
            .iter()
            .any(|platform| matches!(platform.value, Platform::Minecraft(_)));

        (is_pack && !has_minecraft).then(|| FlattenWarning::PackWithoutMinecraft {
            target: self.target.value.name.clone(),
            kind,
            at: self.target.span,
        })
    }
}

impl Display for FlattenWarning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::GroupWithoutTarget {
                label: Some(label), ..
            } => {
                write!(f, "group `{label}` reaches no target")
            }
            Self::GroupWithoutTarget { label: None, .. } => {
                f.write_str("the manifest declares no targets")
            }
            Self::PackWithoutMinecraft { target, kind, .. } => write!(
                f,
                "target `{target}` has no `platform minecraft`, so its {kind} pack names no Minecraft version"
            ),
        }
    }
}

pub fn from_manifest(manifest: &Manifest) -> Result<FlatManifest, FlattenError> {
    let (flat, errors) = from_manifest_collecting(manifest);

    match errors.into_iter().next() {
        Some(error) => Err(error),
        None => Ok(flat),
    }
}

pub fn from_manifest_collecting(manifest: &Manifest) -> (FlatManifest, Vec<FlattenError>) {
    let mut flat = FlatManifest::default();
    let mut errors = Vec::new();
    let whole_file = SourceSpan::from(0..0);
    flatten_group(
        &manifest.root,
        whole_file,
        &Scope::default(),
        &mut flat,
        &mut errors,
    );

    let mut names = HashSet::new();
    for target in flat.targets.iter().map(|entry| &entry.target) {
        if !names.insert(&target.name) {
            errors.push(FlattenError::DuplicateTarget {
                name: target.name.clone(),
                at: target.span,
            });
        }
    }

    flat.warnings.extend(
        flat.targets
            .iter()
            .filter_map(FlatTarget::missing_minecraft_warning),
    );

    (flat, errors)
}

fn flatten_group(
    group: &Group,
    span: SourceSpan,
    inherited: &Scope,
    flat: &mut FlatManifest,
    errors: &mut Vec<FlattenError>,
) {
    let mut scope = inherited.clone();
    scope.extend(group, errors);

    let targets_before = flat.targets.len();

    if !group.targets.is_empty() {
        scope.check_required_platforms(errors);
    }

    flat.targets
        .extend(group.targets.iter().map(|target| FlatTarget {
            target: target.clone(),
            scope: scope.installed_on(target.kind.side()),
        }));

    for subgroup in &group.subgroups {
        flatten_group(subgroup, subgroup.span, &scope, flat, errors);
    }

    if flat.targets.len() == targets_before {
        flat.warnings.push(FlattenWarning::GroupWithoutTarget {
            label: group.label.clone(),
            at: span,
        });
    }
}
