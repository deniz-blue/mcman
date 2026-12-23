use kdl::KdlNode;
use mcman_io::relative_path::RelativePath;
use mcman_kdl::KdlNamedNode;
use mcman_model::{
    addons::{file::FileAddon, version_request::VersionRequest, Addon, AddonKind, AddonSource},
    manifest::Line,
};

use crate::{
    entry_name,
    kdl::{fields, nodes},
    Entry, EntryId, EntryKind, EntrySource, ModrinthRef,
};

pub fn entry_of(node: &KdlNode, id: EntryId, is_in_package: bool) -> Option<Entry> {
    let is_input = node.name().value() == Addon::NODE_NAME;
    if is_in_package && !is_input {
        return None;
    }

    Some(match Line::read(node) {
        Some(Line::Directory { path, .. }) => {
            Entry::new(id, EntryKind::Directory, path.to_string())
        }
        Some(Line::Group(label)) => Entry::new(id, EntryKind::Group, label.unwrap_or_default()),
        Some(Line::Package(package)) => Entry::new(id, EntryKind::Package, package.name),
        Some(Line::Use(addon)) => used(id, &addon.source, node),
        Some(Line::Include(include)) => {
            let mut entry = Entry::new(id, EntryKind::Include, include.location().to_string());
            entry.source = Some(EntrySource::Include(include.kind()));
            entry
        }
        Some(Line::Platform(_) | Line::Target(_) | Line::Meta(_)) => return None,
        None => Entry::new(id, EntryKind::Addon, as_written(node)),
    })
}

fn used(id: EntryId, source: &AddonSource, node: &KdlNode) -> Entry {
    let kind = match source.kind() {
        AddonKind::Folder => EntryKind::CopiedFolder,
        _ => EntryKind::Addon,
    };
    let name = Some(entry_name(source))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| as_written(node));
    let mut entry = Entry::new(id, kind, name);

    entry.source = Some(EntrySource::Addon(source.kind()));
    entry.version = source.version().map(str::to_owned);
    entry.pinned = VersionRequest::of(source.version()).exact().is_some();
    entry.follows_newest = source.follows_newest();
    entry.version_field = source.version_entry().map(|version| version.name);
    entry.fields = fields::of(source, node);

    match source {
        AddonSource::File(file) => entry.details.extend(installed_as(file)),
        AddonSource::Modrinth(modrinth) => {
            entry.modrinth = Some(ModrinthRef {
                version_id: modrinth
                    .version_request()
                    .exact()
                    .filter(|pin| looks_like_version_id(pin))
                    .map(str::to_owned),
                project: modrinth.id.clone(),
                loader: modrinth.loader.clone(),
                ..ModrinthRef::default()
            });
        }
        _ => {}
    }

    entry
}

fn installed_as(file: &FileAddon) -> Option<(&'static str, String)> {
    let own_name = file.from.file_name().and_then(|name| name.to_str());
    let kept_name = own_name.and_then(|name| RelativePath::parse(name).ok());

    (kept_name.as_ref() != Some(&file.path)).then(|| ("path=", file.path.to_string()))
}

fn as_written(node: &KdlNode) -> String {
    let arguments = (0..).map_while(|index| nodes::argument(node, index));

    [node.name().value()]
        .into_iter()
        .chain(arguments)
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn looks_like_version_id(pin: &str) -> bool {
    pin.len() == 8
        && pin.chars().all(|c| c.is_ascii_alphanumeric())
        && pin.chars().any(|c| c.is_ascii_alphabetic())
}
