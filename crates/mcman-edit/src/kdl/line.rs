use std::sync::Arc;

use kdl::KdlNode;
use mcman_io::relative_path::RelativePath;
use mcman_kdl::{Errors, KdlNamedNode, KdlRead, NodeDescription, Position};
use mcman_model::{
    addons::{file::FileAddon, Addon, AddonSource},
    manifest::{Exclude, Group, IncludedFrom, Line, PackageSelection, Target, TargetMeta},
    package::build::{steps::execute::ExecuteStep, PackageBuild},
    platform::Platform,
    satisfies::exact_version,
};

use crate::{
    entry_name,
    kdl::{fields, header, nodes},
    AddonRow, Entry, EntryId, Folder, Listing, Row, Setting, Version,
};

pub fn entry_of(
    node: &KdlNode,
    id: EntryId,
    description: Option<&NodeDescription>,
    platforms_above: &[Platform],
) -> Entry {
    let Some(description) = description else {
        let unknown = Row::Setting(Setting::Unknown(""), Vec::new());

        return Entry::new(id, as_written(node), unknown);
    };
    let fields = || fields::of(node, description);

    match Line::read(node) {
        Some(Line::Directory { path, .. }) => {
            let row = Row::Folder(Folder::Directory, fields());

            Entry::new(id, path.to_string(), row)
        }
        Some(Line::Group(label)) => {
            let group = Group::read_node(node, &mut Errors::default());
            let header = Arc::new(header::within(platforms_above, &group));
            let row = Row::Folder(Folder::Group(header), fields());

            Entry::new(id, label.unwrap_or_default(), row)
        }
        Some(Line::Package(package)) => {
            Entry::new(id, package.name, Row::Folder(Folder::Package, fields()))
        }
        Some(Line::Use(addon)) => used(id, &addon.source, node, description),
        Some(Line::Include(include)) => {
            let name = match &include.pack().from {
                IncludedFrom::Location(location) => location.to_string(),
                IncludedFrom::Use(source) => entry_name(source),
            };

            Entry::new(id, name, Row::Include(include.kind(), fields()))
        }
        Some(Line::Platform(_) | Line::Target(_) | Line::Meta(_)) | None => {
            by_name(node, id, description)
        }
    }
}

fn setting_of(node_name: &'static str) -> Setting {
    match node_name {
        Platform::NODE_NAME => Setting::Platform,
        Target::NODE_NAME => Setting::Target,
        TargetMeta::NODE_NAME => Setting::Meta,
        PackageBuild::NODE_NAME => Setting::Build,
        ExecuteStep::NODE_NAME => Setting::Execute,
        PackageSelection::NODE_NAME => Setting::Select,
        Exclude::NODE_NAME => Setting::Exclude,
        other => Setting::Unknown(other),
    }
}

fn by_name(node: &KdlNode, id: EntryId, description: &NodeDescription) -> Entry {
    if description.name == Addon::NODE_NAME {
        let unreadable = Row::Addon(AddonRow::of(Listing::Unreadable));

        return Entry::new(id, as_written(node), unreadable);
    }
    let setting = setting_of(description.name);
    let name = match setting {
        Setting::Exclude | Setting::Unknown(_) => as_written(node),
        Setting::Platform
        | Setting::Target
        | Setting::Meta
        | Setting::Build
        | Setting::Execute
        | Setting::Select => nodes::argument(node, 0)
            .unwrap_or(description.name)
            .to_owned(),
    };
    let row = Row::Setting(setting, fields::of(node, description));

    Entry::new(id, name, row)
}

fn used(id: EntryId, source: &AddonSource, node: &KdlNode, description: &NodeDescription) -> Entry {
    let written_name = entry_name(source);
    let (name, listing) = if written_name.is_empty() {
        (as_written(node), Listing::Unnamed(source.kind()))
    } else {
        (written_name, Listing::Addon(source.clone()))
    };
    let number = source.version().map(str::to_owned);
    let version = if exact_version(source.version()).is_some() {
        Version::Pinned(number)
    } else if source.follows_latest() {
        Version::Latest(number)
    } else {
        Version::Other(number)
    };
    let details = match source {
        AddonSource::File(file) => installed_as(file),
        _ => None,
    };
    let row = AddonRow {
        version,
        fields: fields::of_source(source, node, description),
        details: details.into_iter().collect(),
        ..AddonRow::of(listing)
    };

    Entry::new(id, name, Row::Addon(row))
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
