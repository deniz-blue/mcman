use std::{
    fmt::Write,
    path::{Path, PathBuf},
};

use clap::Args;
use mcman_io::relative_path::RelativePath;
use mcman_model::{lockfile::lockfile_path, lockfile::Lockfile, platform::Platform};
use mcman_ops::diff::{
    addon::{AddonChange, AddonState},
    files::FileChange,
    platform::PlatformChange,
    revision::LockfileVersion,
    LockfileDiff, TargetedChange,
};
use mcman_types::Side;
use miette::Result;

use crate::cli::{manifest::find_manifest, stdout::print_stdout, ManifestArgs};

#[derive(Debug, Args)]
pub struct DiffArgs {
    #[command(flatten)]
    pub manifest: ManifestArgs,
    /// Older version: a git revision or a lockfile
    #[arg(default_value = "HEAD")]
    pub from: String,
    /// Newer version [default: mcman.lock as it is now]
    pub to: Option<String>,
    /// Print a changelog to paste in Discord or a release
    #[arg(long)]
    pub markdown: bool,
}

impl DiffArgs {
    pub async fn run(self) -> Result<()> {
        let from = self.version_named(&self.from)?;
        let to = match &self.to {
            Some(name) => self.version_named(name)?,
            None => LockfileVersion::File(lockfile_path(&self.manifest_path()?)),
        };
        let (before, after) = (from.read().await?, to.read().await?);
        let diff = LockfileDiff::between(&before, &after);
        let format = if self.markdown {
            Format::Markdown
        } else {
            Format::Terminal
        };

        print_stdout(&format.render(&diff, &after))
    }

    fn manifest_path(&self) -> Result<PathBuf> {
        find_manifest(self.manifest.manifest.as_deref())
    }

    fn version_named(&self, name: &str) -> Result<LockfileVersion> {
        if Path::new(name).is_file() {
            return Ok(LockfileVersion::File(PathBuf::from(name)));
        }

        Ok(LockfileVersion::Revision {
            name: name.to_owned(),
            manifest: self.manifest_path()?,
        })
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Format {
    Terminal,
    Markdown,
}

struct DiffSection {
    title: &'static str,
    lines: Vec<String>,
}

impl Format {
    pub(crate) fn render(self, diff: &LockfileDiff, latest: &Lockfile) -> String {
        if diff.is_empty() {
            return "Nothing changed.\n".to_owned();
        }

        let mut blocks: Vec<String> = Vec::new();
        if let (Self::Markdown, Some(heading)) = (self, pack_heading(latest)) {
            blocks.push(format!("## {}\n", self.text(&heading)));
        }
        blocks.extend(
            self.sections(diff)
                .into_iter()
                .filter(|section| !section.lines.is_empty())
                .map(|section| self.block(&section)),
        );

        blocks.join(match self {
            Self::Terminal => "",
            Self::Markdown => "\n",
        })
    }

    fn block(self, section: &DiffSection) -> String {
        let mut block = match self {
            Self::Terminal => format!("{}\n", section.title.to_lowercase()),
            Self::Markdown => format!("### {}\n", section.title),
        };
        let bullet = match self {
            Self::Terminal => "  ",
            Self::Markdown => "- ",
        };
        for line in &section.lines {
            let _ = writeln!(block, "{bullet}{line}");
        }

        block
    }

    fn target_lines(self, diff: &LockfileDiff) -> Vec<String> {
        let added = diff
            .added_targets
            .iter()
            .map(|name| format!("added {}", self.text(name)));
        let removed = diff
            .removed_targets
            .iter()
            .map(|name| format!("removed {}", self.text(name)));

        added.chain(removed).collect()
    }

    fn sections(self, diff: &LockfileDiff) -> [DiffSection; 7] {
        let mut addons: Vec<&TargetedChange<AddonChange>> = diff.addons.iter().collect();
        addons.sort_by_key(|targeted| targeted.change.current().title.to_lowercase());

        let addon_lines = |wanted: fn(&AddonChange) -> bool| -> Vec<String> {
            addons
                .iter()
                .filter(|targeted| wanted(&targeted.change))
                .map(|targeted| self.addon_line(&targeted.change) + &in_targets(&targeted.only_in))
                .collect()
        };
        [
            DiffSection {
                title: "Platform",
                lines: diff
                    .platforms
                    .iter()
                    .map(|targeted| {
                        self.platform_line(&targeted.change) + &in_targets(&targeted.only_in)
                    })
                    .collect(),
            },
            DiffSection {
                title: "Added",
                lines: addon_lines(|change| matches!(change, AddonChange::Added(_))),
            },
            DiffSection {
                title: "Updated",
                lines: addon_lines(|change| {
                    matches!(change, AddonChange::Changed { before, after }
                        if !before.has_same_files_as(after))
                }),
            },
            DiffSection {
                title: "Changed",
                lines: addon_lines(|change| {
                    matches!(change, AddonChange::Changed { before, after }
                        if before.has_same_files_as(after))
                }),
            },
            DiffSection {
                title: "Removed",
                lines: addon_lines(|change| matches!(change, AddonChange::Removed(_))),
            },
            DiffSection {
                title: "Files",
                lines: diff
                    .files
                    .iter()
                    .map(|targeted| {
                        self.file_line(&targeted.change) + &in_targets(&targeted.only_in)
                    })
                    .collect(),
            },
            DiffSection {
                title: "Targets",
                lines: self.target_lines(diff),
            },
        ]
    }

    fn platform_line(self, change: &PlatformChange) -> String {
        let named = |platform: &Platform| match platform.pinned_version() {
            Some(version) => format!("{} {}", platform.title(), self.text(&version)),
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
                    (true, Some(old), Some(new)) => format!(
                        "{} {} to {}",
                        after.title(),
                        self.text(&old),
                        self.text(&new)
                    ),
                    _ => format!("{} to {}", named(before), named(after)),
                }
            }
        }
    }

    fn addon_line(self, change: &AddonChange) -> String {
        let with_version = |state: &AddonState| match state.version_label() {
            Some(version) => format!("{} {}", self.name(state), self.text(&version)),
            None => self.name(state),
        };

        match change {
            AddonChange::Added(state) | AddonChange::Removed(state) => with_version(state),
            AddonChange::Changed { before, after } => {
                let notes = self.notes(before, after);

                if before.has_same_files_as(after) {
                    return format!("{}: {}", self.name(after), notes.join(", "));
                }

                let mut line = match AddonState::version_step(before, after) {
                    Some((old, new)) => format!(
                        "{} {} to {}",
                        self.name(after),
                        self.text(&old),
                        self.text(&new)
                    ),
                    None => format!("{} (new file)", self.name(after)),
                };
                for note in notes {
                    line.push_str(", ");
                    line.push_str(&note);
                }

                line
            }
        }
    }

    fn notes(self, before: &AddonState, after: &AddonState) -> Vec<String> {
        let folder = |path: &RelativePath| {
            if path.is_root() {
                "the main folder".to_owned()
            } else {
                self.path(path)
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

    fn file_line(self, change: &FileChange) -> String {
        let what = match change {
            FileChange::Added(_) => "added",
            FileChange::Removed(_) => "removed",
            FileChange::Changed(_) => "changed",
        };

        format!("{what} {}", self.path(change.path()))
    }

    fn name(self, state: &AddonState) -> String {
        match (self, &state.page) {
            (Self::Markdown, Some(page)) => format!("[{}](<{page}>)", self.text(&state.title)),
            _ => self.text(&state.title),
        }
    }

    fn path(self, path: &RelativePath) -> String {
        match self {
            Self::Terminal => path.to_string(),
            Self::Markdown => format!("`{path}`"),
        }
    }

    fn text(self, text: &str) -> String {
        match self {
            Self::Terminal => text.to_owned(),
            Self::Markdown => text
                .chars()
                .flat_map(|letter| {
                    let escape = "\\`*_[]~<>".contains(letter).then_some('\\');
                    escape.into_iter().chain([letter])
                })
                .collect(),
        }
    }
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
