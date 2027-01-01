use kdl::KdlNode;
use mcman_io::relative_path::RelativePath;
use mcman_kdl::{Errors, KdlNamedNode, KdlRead, NodeDescription, Position};
use mcman_model::{
    addons::{file::FileAddon, Addon, AddonSource},
    manifest::{IncludedFrom, Line, PackageSelection},
    package::build::{steps::execute::ExecuteStep, PackageBuild},
    version::exact_version,
};

use crate::{
    entry_name,
    kdl::{fields, nodes},
    AddonItem, Entry, EntryId, Item, Listing,
};

pub fn entry_of(node: &KdlNode, id: EntryId, description: Option<&NodeDescription>) -> Entry {
    let Some(description) = description else {
        return Entry::new(id, as_written(node), Item::AsWritten(""));
    };
    let Some(line) = Line::read(node) else {
        return unread(node, id, description.name);
    };
    let name = match &line {
        Line::Use(addon) => return used(id, &addon.source, node),
        Line::Directory { path, .. } => path.to_string(),
        Line::Group(label) => label.clone().unwrap_or_default(),
        Line::Package(package) => package.name.clone(),
        Line::Include(include) => match &include.pack().from {
            IncludedFrom::Location(location) => location.to_string(),
            IncludedFrom::Use(source) => entry_name(source),
        },
        Line::Platform(_) | Line::Target(_) | Line::Meta(_) => {
            first_argument(node, description.name)
        }
    };

    let version = if let Line::Platform(platform) = &line {
        platform.version.clone().or_else(|| platform.build.clone())
    } else if let Line::Meta(meta) = &line {
        meta.get("version").cloned()
    } else {
        None
    };
    let mut entry = Entry::new(id, name, Item::Line(line));
    entry.version = version;

    entry
}

fn first_argument(node: &KdlNode, node_name: &str) -> String {
    nodes::argument(node, 0).unwrap_or(node_name).to_owned()
}

fn unread(node: &KdlNode, id: EntryId, node_name: &'static str) -> Entry {
    let (name, item) = match node_name {
        Addon::NODE_NAME => {
            let unreadable = AddonItem::of(Listing::Unreadable);

            (as_written(node), Item::Addon(unreadable))
        }
        PackageSelection::NODE_NAME => {
            let selection = PackageSelection::read_node(node, &mut Errors::default());

            (first_argument(node, node_name), Item::Select(selection))
        }
        PackageBuild::NODE_NAME | ExecuteStep::NODE_NAME => {
            (first_argument(node, node_name), Item::AsWritten(node_name))
        }
        _ => (as_written(node), Item::AsWritten(node_name)),
    };

    Entry::new(id, name, item)
}

fn used(id: EntryId, source: &AddonSource, node: &KdlNode) -> Entry {
    let written_name = entry_name(source);
    let (name, listing) = if written_name.is_empty() {
        (as_written(node), Listing::Unnamed(source.kind()))
    } else {
        (written_name, Listing::Addon(source.clone()))
    };
    let item = Item::Addon(AddonItem {
        is_pinned: exact_version(source.version()).is_some(),
        ..AddonItem::of(listing)
    });
    let mut entry = Entry::new(id, name, item);
    entry.version = source.version().map(str::to_owned);

    entry
}

pub fn details(node: &KdlNode) -> Vec<(&'static str, String)> {
    let Some(Line::Use(addon)) = Line::read(node) else {
        return Vec::new();
    };
    let AddonSource::File(file) = &addon.source else {
        return Vec::new();
    };

    installed_as(file).into_iter().collect()
}

fn installed_as(file: &FileAddon) -> Option<(&'static str, String)> {
    let own_name = file.from.file_name().and_then(|name| name.to_str());
    let kept_name = own_name.and_then(|name| RelativePath::parse(name).ok());

    (kept_name.as_ref() != Some(&file.path)).then(|| ("filename=", file.path.to_string()))
}

fn as_written(node: &KdlNode) -> String {
    let arguments = (0..).map_while(|index| fields::written(node, "", Position::Argument(index)));

    [node.name().value().to_owned()]
        .into_iter()
        .chain(arguments)
        .collect::<Vec<_>>()
        .join(" ")
}
