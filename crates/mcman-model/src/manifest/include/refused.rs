use kdl::KdlNode;
use mcman_io::{checksum::ChecksumAlgorithm, location::Location};
use mcman_kdl::{push_child, KdlMaybeRead, KdlNamedNode, KdlVariant, KdlWrite, Reader};

use crate::{
    addons::{
        curseforge::CurseForgeAddon, download::DownloadAddon, file::FileAddon, folder::FolderAddon,
        git::GitAddon, Addon, AddonKind, AddonSource, ADDON_TYPE,
    },
    lockfile::line_of,
    manifest::{Exclude, Include},
};

const OLD_FORMATS: [&str; 3] = ["mrpack", "packwiz", "packweave"];
const PATH: &str = "path";
const FILENAME: &str = "filename";

pub(super) fn refuse_source(reader: &mut Reader) -> bool {
    let Some(named) = reader.upcoming_arguments().next() else {
        return false;
    };
    let Some(kind) = AddonKind::ALL.iter().find(|kind| kind.type_name() == named) else {
        let offered: Vec<&str> = AddonKind::ALL
            .iter()
            .filter(|kind| kind.gives_modpacks())
            .map(|kind| kind.type_name())
            .collect();
        reader.unknown_type(ADDON_TYPE.name, named, &offered);

        return true;
    };
    if kind.gives_modpacks() {
        return false;
    }

    let errors_of_the_include = std::mem::take(reader.errors());
    let source = AddonSource::read_with(reader);
    *reader.errors() = errors_of_the_include;
    let used = source.map_or_else(String::new, |source| {
        let line = line_of(&source.to_kdl(Addon::NODE_NAME));

        format!(", write:\n  {line}")
    });
    reader.reject(format!("`{named}` gives no modpacks{used}"));

    true
}

pub(super) fn refuse_old_form(reader: &mut Reader) -> bool {
    let mut arguments = reader.upcoming_arguments();
    let Some(first) = arguments.next() else {
        return false;
    };
    let second = arguments.next();
    drop(arguments);
    let is_curseforge_the_format = first == CurseForgeAddon::TYPE_NAME
        && (second.is_some_and(|second| second.contains(['/', '\\', '.']))
            || nested_use(reader).is_some());
    if !OLD_FORMATS.contains(&first) && !is_curseforge_the_format {
        return false;
    }

    let mut reason = "`include` takes what `use` takes now, not a pack format".to_owned();
    match replacement(reader, second) {
        Some(Replacement {
            line,
            dropped_checksums,
        }) => {
            if dropped_checksums {
                reason.push_str(", and only `include download` takes checksums");
            }
            reader.reject(format!("{reason}, write:\n  {}", line_of(&line)));
        }
        None => reader.reject(reason),
    }

    true
}

struct Replacement {
    line: KdlNode,
    dropped_checksums: bool,
}

fn nested_use<'a>(reader: &mut Reader<'a, '_>) -> Option<&'a KdlNode> {
    reader
        .children()
        .iter()
        .find(|child| child.name().value() == Addon::NODE_NAME)
}

fn replacement(reader: &mut Reader, location: Option<&str>) -> Option<Replacement> {
    let mut line = KdlNode::new(Include::NODE_NAME);
    match nested_use(reader) {
        Some(used) => {
            for entry in used.entries() {
                let name = entry.name().map(|name| name.value());
                if !matches!(name, Some("url" | PATH | FILENAME)) {
                    line.push(entry.clone());
                }
            }
        }
        None => {
            let location = location?;
            let source = match Location::from(location.to_owned()) {
                Location::Url(_) => DownloadAddon::TYPE_NAME,
                Location::Path(_) => FileAddon::TYPE_NAME,
            };
            line.push(source);
            line.push(location);
        }
    }

    let source = line.get(0).and_then(|source| source.as_string());
    let takes_checksums = source == Some(DownloadAddon::TYPE_NAME);
    let mut dropped_checksums = false;
    for algorithm in ChecksumAlgorithm::ALL {
        let Some(digest) = reader.old_property(algorithm.name()) else {
            continue;
        };
        if takes_checksums {
            line.push((algorithm.name(), digest.clone()));
        } else {
            dropped_checksums = true;
        }
    }
    let excludes = reader
        .children()
        .iter()
        .filter(|child| child.name().value() == Exclude::NODE_NAME);
    for exclude in excludes {
        push_child(&mut line, exclude.clone());
    }

    Some(Replacement {
        line,
        dropped_checksums,
    })
}

pub(super) struct Misplaced {
    path: bool,
    filename: bool,
    checksum: Option<&'static str>,
}

impl Misplaced {
    pub(super) fn claim(reader: &mut Reader) -> Self {
        let Some(source) = reader.upcoming_arguments().next() else {
            return Self {
                path: false,
                filename: false,
                checksum: None,
            };
        };
        let takes_a_path = source == GitAddon::TYPE_NAME || source == FolderAddon::TYPE_NAME;
        let path = !takes_a_path && reader.old_property(PATH).is_some();
        let names_a_file = source == FileAddon::TYPE_NAME || source == DownloadAddon::TYPE_NAME;
        let filename = names_a_file && reader.old_property(FILENAME).is_some();
        let mut checksum = None;
        if source != DownloadAddon::TYPE_NAME {
            for algorithm in ChecksumAlgorithm::ALL {
                if reader.old_property(algorithm.name()).is_some() {
                    checksum = Some(algorithm.name());
                }
            }
        }

        Self {
            path,
            filename,
            checksum,
        }
    }

    pub(super) fn refuse(self, reader: &mut Reader, include: Include) -> Option<Include> {
        let source = include.source.type_name();
        let mut reasons = Vec::new();
        if self.path {
            reasons.push(format!(
                "`path=` is where the pack is in a `git` repository or a `folder`, `{source}` gives one file"
            ));
        }
        if self.filename {
            reasons.push(format!("`{FILENAME}=` is only for `use`"));
        }
        if let Some(checksum) = self.checksum {
            reasons.push(format!("`{checksum}=` is only for `include download`"));
        }
        if reasons.is_empty() {
            return Some(include);
        }
        let mut written = include.to_named_kdl();
        written
            .entries_mut()
            .retain(|entry| entry.name().is_none_or(|name| name.value() != FILENAME));
        let line = line_of(&written);
        reader.reject(format!("{}, write:\n  {line}", reasons.join(" and ")));

        None
    }
}
