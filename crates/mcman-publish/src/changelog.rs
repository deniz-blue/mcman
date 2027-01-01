use std::path::Path;

use mcman_model::{manifest::TargetMeta, target::ResolvedTarget};
use mcman_resolve::{git::run_git, identified::IdentifiedFiles};
use miette::Result;

mod addon_changes;
mod listed_addon;
mod platform_changes;
mod tag;

use crate::changelog::{addon_changes::AddonChanges, listed_addon::escaped, tag::Tag};

pub enum PreviousRelease {
    Tagged { tag: String, target: ResolvedTarget },
    NotFound { reason: String },
}

#[derive(Default)]
struct ChangeLines {
    added: Vec<String>,
    updated: Vec<String>,
    removed: Vec<String>,
}

pub async fn previous_release(
    manifest: &Path,
    target: &str,
    version: &str,
) -> Result<PreviousRelease> {
    let folder = manifest
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let at = folder.to_string_lossy();
    let newest_first = ["-C", &*at, "tag", "--merged", "HEAD", "--sort=-creatordate"];
    let tags = run_git("tag", &at, &newest_first).await.unwrap_or_default();
    let Some(name) = tags
        .lines()
        .find(|tag| tag.strip_prefix('v').unwrap_or(tag) != version)
    else {
        return Ok(PreviousRelease::NotFound {
            reason: "there is no earlier git tag".to_owned(),
        });
    };

    Tag { folder: &at, name }.release_of(manifest, target).await
}

pub fn markdown_between(
    before: &ResolvedTarget,
    after: &ResolvedTarget,
    identified: &IdentifiedFiles,
    meta: &TargetMeta,
) -> String {
    let mut lines = ChangeLines::default();
    lines.add_platforms(&before.platforms, &after.platforms);
    AddonChanges::between(before, after, identified).add_to(&mut lines);
    let sections: Vec<String> = [
        ("Added", lines.added),
        ("Updated", lines.updated),
        ("Removed", lines.removed),
    ]
    .into_iter()
    .filter(|(_, lines)| !lines.is_empty())
    .map(|(title, lines)| format!("### {title}\n- {}\n", lines.join("\n- ")))
    .collect();
    if sections.is_empty() {
        return "Nothing changed.\n".to_owned();
    }
    let heading = pack_heading(meta).map(|heading| format!("## {}\n", escaped(&heading)));

    heading
        .into_iter()
        .chain(sections)
        .collect::<Vec<_>>()
        .join("\n")
}

fn pack_heading(meta: &TargetMeta) -> Option<String> {
    let name = meta.get("name")?;

    Some(match meta.get("version") {
        Some(version) => format!("{name} {version}"),
        None => name.clone(),
    })
}
