use std::path::Path;

use miette::{IntoDiagnostic, Result};

use crate::{diff::LockfileVersion, resolve::run_git};

pub async fn previous_release_tag(
    manifest: &Path,
    target: &str,
    version: &str,
) -> Result<Option<String>> {
    let folder = manifest
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let at = folder.to_string_lossy();
    let newest_first = ["-C", &*at, "tag", "--merged", "HEAD", "--sort=-creatordate"];
    let Ok(tags) = run_git("tag", &at, &newest_first).await else {
        return Ok(None);
    };

    for tag in tags.lines() {
        let tagged = LockfileVersion::Revision {
            name: format!("refs/tags/{tag}"),
            manifest: manifest.to_owned(),
        };
        let lockfile = tagged.read().await.into_diagnostic()?;
        let tagged_version = lockfile
            .target(target)
            .and_then(|target| target.meta.get("version"));
        if tagged_version.map(String::as_str) != Some(version) {
            return Ok(Some(tag.to_owned()));
        }
    }

    Ok(None)
}
