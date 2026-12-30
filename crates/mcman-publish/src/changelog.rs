use std::path::Path;

use mcman_model::lockfile::Lockfile;
use miette::{IntoDiagnostic, Result};

use mcman_ops::diff::revision::{LockfileVersion, LockfileVersionError};
use mcman_resolve::git::run_git;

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
                return not_found(format!(
                    "the `mcman.lock` at `{tag}` cannot be read, and `mcman diff {tag}` says why"
                ));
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
