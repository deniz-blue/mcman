use std::{fmt, path::Path};

use mcman_edit::kdl::use_line;

use crate::pull::change::{ByHandReason, Change, Event, NewUse, ProjectCopy, PullAction};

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
        if self.is_a_folder_of_files() {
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
                Event::NewVersion
                | Event::Removed
                | Event::Disabled
                | Event::Changed
                | Event::Renamed => "also used by",
            };
            notes.push(format!("{reaches} {}", self.also_reaches.join(", ")));
        }
        if notes.is_empty() {
            Ok(())
        } else {
            write!(f, " ({})", notes.join("; "))
        }
    }
}

impl fmt::Display for PullAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Add(added) => write!(f, "{added}"),
            Self::SetVersion { entry, release, .. } => {
                write!(f, "update {} to {}", entry.name, release.number)
            }
            Self::Replace { entry, with, .. } => {
                let line = use_line(&with.addon.source, with.written_side);
                write!(f, "replace {} with `{line}`", entry.name)
            }
            Self::Remove { entry, .. } => write!(f, "remove {}", entry.name),
            Self::CopyToProject { copies, folder } => {
                write_destination(f, copies, folder.as_ref())?;
                match self.added_uses().as_slice() {
                    [] => Ok(()),
                    [only] => write!(f, ", {only}"),
                    many => write!(f, ", add {} `use` lines", many.len()),
                }
            }
            Self::ByHand { reason } => write!(f, "{reason}"),
        }
    }
}

impl fmt::Display for NewUse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "add `{}`",
            use_line(&self.addon.source, self.written_side)
        )
    }
}

impl fmt::Display for ByHandReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ComesFromNoLine { replaces } => write!(
                f,
                "a new version of `{replaces}`, change it where it comes from"
            ),
            Self::SameAsInstalled { installed } => write!(
                f,
                "the same file as `{installed}`, which mcman installs, so delete this one"
            ),
            Self::AnotherVersionListed { entry } => {
                write!(f, "another version of `{entry}` is already listed")
            }
            Self::NewVersionInFolder { folder } => write!(
                f,
                "a new version of a file in `{}`, swap it there",
                folder.display()
            ),
            Self::NewVersionOfOneFile { entry } => write!(
                f,
                "a new version of one of the files of `{entry}`, change it there"
            ),
            Self::NewVersionFromInclude { entry } => write!(
                f,
                "a new version of a file from `{entry}`, change it in that pack"
            ),
            Self::NewVersionFromPackage { package } => {
                write!(f, "a new version of a file package `{package}` makes")
            }
            Self::VersionWithoutFile { entry } => write!(f, "a version of `{entry}` with no file"),
            Self::AnotherCopy { of } => write!(f, "another copy of the mod in `{of}`"),
            Self::RemoveWhereItComesFrom => f.write_str("take it out where it comes from"),
            Self::DeleteInProject { file } => {
                write!(f, "delete {} in the project", file.display())
            }
            Self::LineInstallsOtherFiles { entry } => {
                write!(f, "`{entry}` also installs other files, so change it there")
            }
            Self::RemoveFromInclude { entry } => {
                write!(f, "comes from `{entry}`, take it out of that pack")
            }
            Self::MadeByPackage { package } => write!(f, "package `{package}` makes it"),
            Self::InstalledByMcman => f.write_str("mcman installed it"),
            Self::InstalledFor { entry } => write!(f, "mcman installed it for `{entry}`"),
        }
    }
}

fn write_destination(
    f: &mut fmt::Formatter<'_>,
    copies: &[ProjectCopy],
    folder: Option<&NewUse>,
) -> fmt::Result {
    if let Some(from) = folder.and_then(|folder| folder.addon.source.local_path()) {
        return write!(f, "copy to {}", path_clean::clean(from).display());
    }

    match (copies, shared_folder(copies)) {
        ([only], _) => write!(f, "copy to {}", only.to.display()),
        (_, Some(folder)) => write!(f, "copy to {}", folder.display()),
        (many, None) => write!(f, "copy {} files into the project", many.len()),
    }
}

fn shared_folder(copies: &[ProjectCopy]) -> Option<&Path> {
    let first = copies.first()?.to.parent()?;

    first
        .ancestors()
        .find(|folder| copies.iter().all(|copy| copy.to.starts_with(folder)))
        .filter(|folder| !folder.as_os_str().is_empty())
}
