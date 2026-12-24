use std::{
    fmt,
    path::{Path, PathBuf},
};

use mcman_edit::Release;
use mcman_io::relative_path::RelativePath;
use mcman_model::addons::{file::FileAddon, AddonMeta, AddonSource};
use mcman_store::{ObjectKey, StoredObject};
use mcman_types::Side;
use miette::SourceSpan;

#[derive(Clone, Debug)]
pub struct Change {
    pub path: String,
    pub display_name: String,
    pub new_version: Option<String>,
    pub changed_lines: Option<usize>,
    pub files: Vec<RelativePath>,
    pub event: Event,
    pub action: Action,
    pub is_conflict: bool,
    pub also_reaches: Vec<String>,
    pub is_picked_by_default: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Event {
    Added,
    NewVersion,
    Removed,
    Disabled,
    Changed,
    Renamed,
}

#[derive(Clone, Debug)]
pub enum Action {
    Add(NewUse),
    SetVersion {
        entry: WrittenEntry,
        release: Release,
        file: FolderFile,
        replaces: Vec<RelativePath>,
    },
    Replace {
        entry: WrittenEntry,
        with: NewUse,
        replaces: Vec<RelativePath>,
    },
    Remove {
        entry: WrittenEntry,
        is_used_by_another_non_pack_target: bool,
    },
    CopyToProject {
        copies: Vec<ProjectCopy>,
        folder: Option<NewUse>,
    },
    ByHand {
        reason: String,
    },
}

#[derive(Clone, Debug)]
pub struct WrittenEntry {
    pub name: String,
    pub span: SourceSpan,
}

#[derive(Clone, Debug)]
pub struct NewUse {
    pub source: AddonSource,
    pub directory: RelativePath,
    pub side: Option<Side>,
    pub copy: Option<ProjectCopy>,
    pub(crate) file: Option<FolderFile>,
}

impl NewUse {
    fn line(&self) -> String {
        match &self.source {
            AddonSource::Modrinth(addon) => match &addon.version {
                Some(version) => format!("use modrinth {} version={version}", addon.id),
                None => format!("use modrinth {}", addon.id),
            },
            AddonSource::File(addon) => format!("use file \"{}\"", addon.from.display()),
            AddonSource::Folder(addon) => format!("use folder \"{}\"", addon.from.display()),
            other => format!("use {}", other.name()),
        }
    }

    pub(crate) fn of_project_file(file: &RelativePath, to: &Path) -> Self {
        Self {
            source: AddonSource::File(FileAddon {
                from: PathBuf::from(format!("./{}", to.display())),
                path: file.without_parent(),
                url: None,
            }),
            directory: file.parent().unwrap_or_default(),
            side: None,
            copy: None,
            file: None,
        }
    }
}

fn shared_folder(copies: &[ProjectCopy]) -> Option<&Path> {
    let first = copies.first()?.to.parent()?;

    first
        .ancestors()
        .find(|folder| copies.iter().all(|copy| copy.to.starts_with(folder)))
        .filter(|folder| !folder.as_os_str().is_empty())
}

pub(crate) fn added_uses(copies: &[ProjectCopy], folder: Option<&NewUse>) -> Vec<NewUse> {
    match folder {
        Some(folder) => vec![folder.clone()],
        None => copies
            .iter()
            .filter(|copy| !copy.is_declared)
            .map(|copy| NewUse::of_project_file(&copy.file, &copy.to))
            .collect(),
    }
}

#[derive(Clone, Debug)]
pub struct ProjectCopy {
    pub file: RelativePath,
    pub to: PathBuf,
    pub is_declared: bool,
    pub(crate) content: FolderFile,
    pub(crate) replaces: Option<ObjectKey>,
}

#[derive(Clone, Debug)]
pub struct FolderFile {
    pub path: RelativePath,
    pub(crate) content: StoredObject,
    pub(crate) executable: bool,
}

impl ProjectCopy {
    pub fn overwrites(&self) -> bool {
        self.replaces
            .as_ref()
            .is_some_and(|key| *key != self.content.content.key)
    }
}

impl Change {
    pub fn replaced_files(&self) -> &[RelativePath] {
        match &self.action {
            Action::SetVersion { replaces, .. } | Action::Replace { replaces, .. } => replaces,
            _ => &[],
        }
    }

    pub fn can_be_taken(&self) -> bool {
        !matches!(self.action, Action::ByHand { .. })
    }

    pub fn is_taken_with_all(&self) -> bool {
        let takes_from_another = matches!(
            self.action,
            Action::Remove {
                is_used_by_another_non_pack_target: true,
                ..
            }
        );

        self.can_be_taken() && !self.is_conflict && !takes_from_another
    }
}

impl fmt::Display for Event {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::Added => "new",
            Self::NewVersion => "new version",
            Self::Removed => "removed",
            Self::Disabled => "disabled",
            Self::Changed => "changed",
            Self::Renamed => "renamed",
        })
    }
}

impl fmt::Display for Change {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.path)?;
        if self.files.len() > 1 && self.path.ends_with('/') {
            write!(f, " ({} files)", self.files.len())?;
        }
        write!(f, ": {}", self.action)?;

        let mut notes = Vec::new();
        if self.is_conflict {
            notes.push("conflict, the project changed it since the last build".to_owned());
        }
        if !self.also_reaches.is_empty() {
            let reaches = match self.event {
                Event::Added => "also goes to",
                _ => "also used by",
            };
            notes.push(format!("{reaches} {}", self.also_reaches.join(", ")));
        }
        match notes.is_empty() {
            true => Ok(()),
            false => write!(f, " ({})", notes.join("; ")),
        }
    }
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Add(added) => write!(f, "{added}"),
            Self::SetVersion { entry, release, .. } => {
                write!(f, "update {} to {}", entry.name, release.version_number)
            }
            Self::Replace { entry, with, .. } => {
                write!(f, "replace {} with `{}`", entry.name, with.line())
            }
            Self::Remove { entry, .. } => write!(f, "remove {}", entry.name),
            Self::CopyToProject { copies, folder } => {
                match (
                    copies.as_slice(),
                    folder.as_ref().map(|folder| &folder.source),
                ) {
                    (_, Some(AddonSource::Folder(folder))) => {
                        write!(f, "copy to {}", path_clean::clean(&folder.from).display())?
                    }
                    ([only], _) => write!(f, "copy to {}", only.to.display())?,
                    (many, _) => match shared_folder(many) {
                        Some(folder) => write!(f, "copy to {}", folder.display())?,
                        None => write!(f, "copy {} files into the project", many.len())?,
                    },
                }
                match added_uses(copies, folder.as_ref()).as_slice() {
                    [] => Ok(()),
                    [only] => write!(f, ", {only}"),
                    many => write!(f, ", add {} `use` lines", many.len()),
                }
            }
            Self::ByHand { reason } => f.write_str(reason),
        }
    }
}

impl fmt::Display for NewUse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "add `{}", self.line())?;
        if let Some(side) = self.side {
            write!(f, " {}={side}", AddonMeta::SIDE_PROPERTY)?;
        }
        f.write_str("`")
    }
}
