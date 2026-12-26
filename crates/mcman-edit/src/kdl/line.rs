use kdl::KdlNode;
use mcman_io::relative_path::RelativePath;
use mcman_kdl::{KdlNamedNode, NodeDescription, Position};
use mcman_model::{
    addons::{
        file::FileAddon, modrinth::looks_like_version_id, version_request::VersionRequest, Addon,
        AddonKind, AddonSource,
    },
    manifest::{Exclude, IncludedFrom, Line, PackageSelection, Target, TargetMeta},
    package::build::{steps::execute::ExecuteStep, PackageBuild},
    platform::Platform,
};

use crate::{
    entry_name,
    kdl::{fields, nodes},
    Entry, EntryId, EntryKind, EntrySource, Field, FieldKind, ModrinthRef,
};

pub fn entry_of(node: &KdlNode, id: EntryId, description: Option<&NodeDescription>) -> Entry {
    let Some(description) = description else {
        return Entry::new(id, EntryKind::Unknown, as_written(node));
    };
    let mut entry = match Line::read(node) {
        Some(Line::Directory { path, .. }) => {
            Entry::new(id, EntryKind::Directory, path.to_string())
        }
        Some(Line::Group(label)) => Entry::new(id, EntryKind::Group, label.unwrap_or_default()),
        Some(Line::Package(package)) => Entry::new(id, EntryKind::Package, package.name),
        Some(Line::Use(addon)) => used(id, &addon.source, node, description),
        Some(Line::Include(include)) => {
            let name = match &include.pack().from {
                IncludedFrom::Location(location) => location.to_string(),
                IncludedFrom::Use(source) => entry_name(source),
            };
            let mut entry = Entry::new(id, EntryKind::Include, name);
            entry.source = Some(EntrySource::Include(include.kind()));
            entry
        }
        Some(Line::Platform(_) | Line::Target(_) | Line::Meta(_)) | None => {
            by_name(node, id, description)
        }
    };
    if !matches!(entry.kind, EntryKind::Addon | EntryKind::CopiedFolder) {
        describe(&mut entry, node, description);
    }
    entry.node = description.name;
    let already_has_its_source = entry.kind == EntryKind::Include;
    entry.takes = description
        .children
        .iter()
        .map(|child| child.name)
        .filter(|child| !(already_has_its_source && *child == Addon::NODE_NAME))
        .collect();

    entry
}

fn kind_of(node_name: &str) -> EntryKind {
    match node_name {
        Addon::NODE_NAME => EntryKind::Addon,
        Platform::NODE_NAME => EntryKind::Platform,
        Target::NODE_NAME => EntryKind::Target,
        TargetMeta::NODE_NAME => EntryKind::Meta,
        PackageBuild::NODE_NAME => EntryKind::Build,
        ExecuteStep::NODE_NAME => EntryKind::Execute,
        PackageSelection::NODE_NAME => EntryKind::Select,
        Exclude::NODE_NAME => EntryKind::Exclude,
        _ => EntryKind::Unknown,
    }
}

fn is_a_version(field: &Field) -> bool {
    matches!(field.kind, FieldKind::PlatformVersion(_))
        || ["version", "build"].contains(&field.name.as_str())
}

fn by_name(node: &KdlNode, id: EntryId, description: &NodeDescription) -> Entry {
    let kind = kind_of(description.name);
    let name = match kind {
        EntryKind::Addon | EntryKind::Exclude | EntryKind::Unknown => as_written(node),
        _ => nodes::argument(node, 0)
            .unwrap_or(description.name)
            .to_owned(),
    };

    Entry::new(id, kind, name)
}

fn describe(entry: &mut Entry, node: &KdlNode, description: &NodeDescription) {
    entry.fields = fields::of(node, description);

    let mut versions = entry.fields.iter().filter(|field| is_a_version(field));
    let has_a_version = versions.clone().next().is_some();
    let written = versions.find_map(|field| field.value.clone());
    entry.follows_latest = entry.kind == EntryKind::Platform && has_a_version && written.is_none();
    entry.version = written;
}

fn used(id: EntryId, source: &AddonSource, node: &KdlNode, description: &NodeDescription) -> Entry {
    let kind = match source.kind() {
        AddonKind::Folder => EntryKind::CopiedFolder,
        _ => EntryKind::Addon,
    };
    let written_name = entry_name(source);
    let is_missing_its_name = written_name.is_empty();
    let name = match is_missing_its_name {
        true => as_written(node),
        false => written_name,
    };
    let mut entry = Entry::new(id, kind, name);
    entry.is_missing_its_name = is_missing_its_name;
    entry.addon = (!is_missing_its_name).then(|| source.clone());

    entry.source = Some(EntrySource::Addon(source.kind()));
    entry.version = source.version().map(str::to_owned);
    entry.pinned = VersionRequest::of(source.version()).exact().is_some();
    entry.follows_latest = source.follows_latest();
    entry.version_field = source.version_entry().map(|version| version.name);
    entry.fields = fields::of_source(source, node, description);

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
    let arguments = (0..).map_while(|index| fields::written(node, "", Position::Argument(index)));

    [node.name().value().to_owned()]
        .into_iter()
        .chain(arguments)
        .collect::<Vec<_>>()
        .join(" ")
}
