use std::path::{Path, PathBuf};

use mcman_edit::ProjectVersion;
use mcman_io::relative_path::RelativePath;
use mcman_model::addons::{file::FileAddon, folder::FolderAddon, Addon, AddonMeta, AddonSource};
use mcman_store::ObjectKey;
use mcman_types::Side;

use mcman_resolve::{declared::WrittenEntry, package_cache::object_file::ObjectFile};

#[derive(Clone, Debug)]
pub struct Change {
    pub path: String,
    pub display_name: String,
    pub new_version: Option<String>,
    pub changed_lines: Option<usize>,
    pub files: Vec<RelativePath>,
    pub event: Event,
    pub action: PullAction,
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
pub enum PullAction {
    Add(NewUse),
    SetVersion {
        entry: WrittenEntry,
        release: ProjectVersion,
        file: ObjectFile,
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
        reason: ByHandReason,
    },
}

#[derive(Clone, Debug)]
pub enum ByHandReason {
    ComesFromNoLine { replaces: RelativePath },
    SameAsInstalled { installed: RelativePath },
    AnotherVersionListed { entry: String },
    NewVersionInFolder { folder: PathBuf },
    NewVersionOfOneFile { entry: String },
    NewVersionFromInclude { entry: String },
    NewVersionFromPackage { package: String },
    VersionWithoutFile { entry: String },
    AnotherCopy { of: RelativePath },
    RemoveWhereItComesFrom,
    DeleteInProject { file: PathBuf },
    LineInstallsOtherFiles { entry: String },
    RemoveFromInclude { entry: String },
    MadeByPackage { package: String },
    InstalledByMcman,
    InstalledFor { entry: String },
}

#[derive(Clone, Debug)]
pub struct NewUse {
    pub addon: Addon,
    pub directory: RelativePath,
    pub written_side: Option<Side>,
    pub copy: Option<ProjectCopy>,
    pub file: Option<ObjectFile>,
}

#[derive(Clone, Debug)]
pub struct ProjectCopy {
    pub file: ObjectFile,
    pub to: PathBuf,
    pub is_declared: bool,
    pub(crate) replaces: Option<ObjectKey>,
}

impl Change {
    pub fn new(path: &RelativePath, event: Event, action: PullAction) -> Self {
        Self {
            path: path.to_string(),
            display_name: path.to_string(),
            new_version: None,
            changed_lines: None,
            files: vec![path.clone()],
            event,
            action,
            is_conflict: false,
            also_reaches: Vec::new(),
            is_picked_by_default: false,
        }
    }

    pub(crate) fn by_hand(path: &RelativePath, event: Event, reason: ByHandReason) -> Self {
        Self::new(path, event, PullAction::ByHand { reason })
    }

    pub fn can_be_taken(&self) -> bool {
        !matches!(self.action, PullAction::ByHand { .. })
    }

    pub fn is_a_folder_of_files(&self) -> bool {
        self.files.len() > 1 && self.path.ends_with('/')
    }

    pub fn can_be_taken_file_by_file(&self) -> bool {
        matches!(self.action, PullAction::CopyToProject { .. }) && self.files.len() > 1
    }

    pub fn is_taken_with_all(&self) -> bool {
        let takes_from_another = matches!(
            self.action,
            PullAction::Remove {
                is_used_by_another_non_pack_target: true,
                ..
            }
        );

        self.can_be_taken() && !self.is_conflict && !takes_from_another
    }
}

impl PullAction {
    pub(crate) fn project_copies(&self) -> Vec<&ProjectCopy> {
        match self {
            Self::CopyToProject { copies, .. } => copies.iter().collect(),
            Self::Add(added) | Self::Replace { with: added, .. } => added.copy.iter().collect(),
            Self::SetVersion { .. } | Self::Remove { .. } | Self::ByHand { .. } => Vec::new(),
        }
    }

    pub(crate) fn added_uses(&self) -> Vec<NewUse> {
        match self {
            Self::Add(added) => vec![added.clone()],
            Self::CopyToProject {
                folder: Some(folder),
                ..
            } => vec![folder.clone()],
            Self::CopyToProject { copies, .. } => copies
                .iter()
                .filter(|copy| !copy.is_declared)
                .map(|copy| NewUse::of_project_file(&copy.file.path, &copy.to))
                .collect(),
            Self::SetVersion { .. }
            | Self::Replace { .. }
            | Self::Remove { .. }
            | Self::ByHand { .. } => Vec::new(),
        }
    }
}

impl NewUse {
    pub fn new(source: AddonSource, directory: RelativePath) -> Self {
        Self {
            addon: Addon {
                source,
                meta: AddonMeta::default(),
            },
            directory,
            written_side: None,
            copy: None,
            file: None,
        }
    }

    pub(crate) fn of_project_file(file: &RelativePath, to: &Path) -> Self {
        let source = AddonSource::File(FileAddon {
            from: PathBuf::from(format!("./{}", to.display())),
            path: file.without_parent(),
        });

        Self::new(source, file.parent().unwrap_or_default())
    }

    pub(crate) fn of_project_folder(directory: RelativePath, folder: &Path) -> Self {
        let source = AddonSource::Folder(FolderAddon {
            from: PathBuf::from(format!("./{}", folder.display())),
        });

        Self::new(source, directory)
    }

    pub(crate) fn of_copy(copy: ProjectCopy) -> Self {
        let new = Self::of_project_file(&copy.file.path, &copy.to);

        Self {
            copy: Some(copy),
            ..new
        }
    }

    pub(crate) fn installed_file(&self) -> Option<&ObjectFile> {
        self.file
            .as_ref()
            .or_else(|| self.copy.as_ref().map(|copy| &copy.file))
    }
}

impl ProjectCopy {
    pub fn overwrites(&self) -> bool {
        self.replaces
            .as_ref()
            .is_some_and(|key| *key != self.file.object.key)
    }
}
