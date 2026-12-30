use std::path::Path;

use mcman_io::relative_path::RelativePath;
use mcman_model::{lockfile::Lockfile, platform::Platform};
use mcman_ops::diff::{
    addon::{AddonChange, AddonState},
    files::FileChange,
    platform::PlatformChange,
    revision::{LockfileVersion, LockfileVersionError},
    LockfileDiff, TargetedChange,
};
use mcman_resolve::git::run_git;
use mcman_types::Side;
use miette::{IntoDiagnostic, Result};

pub enum PreviousRelease {
    Tagged { tag: String, lockfile: Lockfile },
    NotFound { reason: String },
}

pub async fn previous_release(
    manifest: &Path,
    target: &str,
    version: &str,
) -> Result<PreviousRelease> {
    let not_found = |reason: String| Ok(PreviousRelease::NotFound { reason });
    let no_earlier_tag = || not_found("there is no earlier git tag".to_owned());
    let folder = manifest
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let at = folder.to_string_lossy();
    let newest_first = ["-C", &*at, "tag", "--merged", "HEAD", "--sort=-creatordate"];
    let Ok(tags) = run_git("tag", &at, &newest_first).await else {
        return no_earlier_tag();
    };

    for tag in tags.lines() {
        let tagged = LockfileVersion::Revision {
            name: format!("refs/tags/{tag}"),
            manifest: manifest.to_owned(),
        };
        let lockfile = match tagged.read().await {
            Ok(lockfile) => lockfile,
            Err(LockfileVersionError::Parse(_)) => {
                return not_found(format!("the `mcman.lock` at `{tag}` cannot be read"));
            }
            Err(error) => return Err(error).into_diagnostic(),
        };
        let Some(tagged_version) = lockfile
            .target(target)
            .map(|tagged| tagged.meta.get("version").cloned())
        else {
            return not_found(format!("`{tag}` has no `{target}` target"));
        };
        if tagged_version.as_deref() != Some(version) {
            return Ok(PreviousRelease::Tagged {
                tag: tag.to_owned(),
                lockfile,
            });
        }
    }

    no_earlier_tag()
}

pub fn markdown_between(before: &Lockfile, after: &Lockfile) -> String {
    let diff = LockfileDiff::between(before, after);
    if diff.is_empty() {
        return "Nothing changed.\n".to_owned();
    }
    let heading = pack_heading(after).map(|heading| format!("## {}\n", escaped(&heading)));
    let listed = sections(&diff)
        .into_iter()
        .filter(|(_, lines)| !lines.is_empty())
        .map(|(title, lines)| format!("### {title}\n- {}\n", lines.join("\n- ")));

    heading
        .into_iter()
        .chain(listed)
        .collect::<Vec<_>>()
        .join("\n")
}

fn sections(diff: &LockfileDiff) -> [(&'static str, Vec<String>); 7] {
    let mut addons: Vec<&TargetedChange<AddonChange>> = diff.addons.iter().collect();
    addons.sort_by_key(|targeted| targeted.change.current().title.to_lowercase());

    let addon_lines = |wanted: fn(&AddonChange) -> bool| -> Vec<String> {
        addons
            .iter()
            .filter(|targeted| wanted(&targeted.change))
            .map(|targeted| addon_line(&targeted.change) + &in_targets(&targeted.only_in))
            .collect()
    };
    let platforms = diff
        .platforms
        .iter()
        .map(|targeted| platform_line(&targeted.change) + &in_targets(&targeted.only_in))
        .collect();
    let files = diff
        .files
        .iter()
        .map(|targeted| file_line(&targeted.change) + &in_targets(&targeted.only_in))
        .collect();
    let added = diff.added_targets.iter();
    let removed = diff.removed_targets.iter();
    let targets = added
        .map(|name| format!("added {}", escaped(name)))
        .chain(removed.map(|name| format!("removed {}", escaped(name))))
        .collect();

    [
        ("Platform", platforms),
        (
            "Added",
            addon_lines(|change| matches!(change, AddonChange::Added(_))),
        ),
        (
            "Updated",
            addon_lines(|change| {
                matches!(change, AddonChange::Changed { before, after }
                    if !before.has_same_files_as(after))
            }),
        ),
        (
            "Changed",
            addon_lines(|change| {
                matches!(change, AddonChange::Changed { before, after }
                    if before.has_same_files_as(after))
            }),
        ),
        (
            "Removed",
            addon_lines(|change| matches!(change, AddonChange::Removed(_))),
        ),
        ("Files", files),
        ("Targets", targets),
    ]
}

fn platform_line(change: &PlatformChange) -> String {
    let named = |platform: &Platform| match platform.pinned_version() {
        Some(version) => format!("{} {}", platform.title(), escaped(&version)),
        None => platform.title().to_owned(),
    };

    match change {
        PlatformChange::Added(platform) => format!("added {}", named(platform)),
        PlatformChange::Removed(platform) => format!("removed {}", named(platform)),
        PlatformChange::Changed { before, after } => {
            match (
                before.kind == after.kind,
                before.pinned_version(),
                after.pinned_version(),
            ) {
                (true, Some(old), Some(new)) => {
                    format!("{} {} to {}", after.title(), escaped(&old), escaped(&new))
                }
                _ => format!("{} to {}", named(before), named(after)),
            }
        }
    }
}

fn addon_line(change: &AddonChange) -> String {
    match change {
        AddonChange::Added(state) | AddonChange::Removed(state) => match state.version_label() {
            Some(version) => format!("{} {}", linked_title(state), escaped(&version)),
            None => linked_title(state),
        },
        AddonChange::Changed { before, after } => {
            let title = linked_title(after);
            let notes = notes(before, after);

            if before.has_same_files_as(after) {
                return format!("{title}: {}", notes.join(", "));
            }
            let step = match AddonState::version_step(before, after) {
                Some((old, new)) => format!("{title} {} to {}", escaped(&old), escaped(&new)),
                None => format!("{title} (new file)"),
            };

            [step]
                .into_iter()
                .chain(notes)
                .collect::<Vec<_>>()
                .join(", ")
        }
    }
}

fn notes(before: &AddonState, after: &AddonState) -> Vec<String> {
    let folder = |path: &RelativePath| {
        if path.is_root() {
            "the main folder".to_owned()
        } else {
            format!("`{path}`")
        }
    };
    let source = (before.source != after.source).then(|| format!("now from {}", after.source));
    let side = (before.side != after.side).then(|| {
        match after.side {
            Side::Client => "now client only",
            Side::Server => "now server only",
            Side::Both => "now for client and server",
        }
        .to_owned()
    });
    let moved = (before.folder != after.folder).then(|| {
        format!(
            "moved from {} to {}",
            folder(&before.folder),
            folder(&after.folder)
        )
    });

    [source, side, moved].into_iter().flatten().collect()
}

fn file_line(change: &FileChange) -> String {
    let what = match change {
        FileChange::Added(_) => "added",
        FileChange::Removed(_) => "removed",
        FileChange::Changed(_) => "changed",
    };

    format!("{what} `{}`", change.path())
}

fn linked_title(state: &AddonState) -> String {
    match &state.page {
        Some(page) => format!("[{}](<{page}>)", escaped(&state.title)),
        None => escaped(&state.title),
    }
}

fn escaped(text: &str) -> String {
    text.chars()
        .flat_map(|letter| {
            let escape = "\\`*_[]~<>".contains(letter).then_some('\\');
            escape.into_iter().chain([letter])
        })
        .collect()
}

fn in_targets(names: &[String]) -> String {
    if names.is_empty() {
        String::new()
    } else {
        format!(" (in {})", names.join(", "))
    }
}

fn pack_heading(lockfile: &Lockfile) -> Option<String> {
    let shared = |key: &str| {
        let mut values = lockfile.targets.iter().map(|target| target.meta.get(key));
        let first = values.next()??;

        values
            .all(|value| value == Some(first))
            .then(|| first.clone())
    };
    let name = shared("name")?;

    Some(match shared("version") {
        Some(version) => format!("{name} {version}"),
        None => name,
    })
}
