use mcman_io::relative_path::RelativePath;
use mcman_kdl::{
    ChildNode, EntryDescription, KdlMaybeRead, KdlNamedNode, KdlRead, Reader, Spanned, ValueKind,
};

use crate::{
    addons::{Addon, AddonMeta},
    manifest::{directory::DirectoryReading, Directory, Include, Package, Target, TargetMeta},
    platform::Platform,
};

const LABEL: EntryDescription =
    EntryDescription::new("label", ValueKind::Text, "what the group is called");

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Group {
    pub label: Option<String>,
    pub platforms: Vec<Spanned<Platform>>,
    pub includes: Vec<Spanned<Include>>,
    pub directories: Vec<Spanned<Directory>>,
    pub targets: Vec<Spanned<Target>>,
    pub subgroups: Vec<Spanned<Group>>,
    pub meta: TargetMeta,
}

impl KdlNamedNode for Group {
    const NODE_NAME: &'static str = "group";
    const MEANING: &'static str = "targets that share what is written in it";
}

#[derive(Default)]
struct GroupReading {
    group: Group,
    outside_any_folder: Directory,
}

const GROUP_CHILDREN: &[ChildNode<GroupReading>] = &[
    ChildNode::of::<Group>(|reading, node, errors| {
        let subgroup = Group::read_spanned(node, errors);
        reading.group.subgroups.push(subgroup);
    }),
    ChildNode::of::<DirectoryReading>(|reading, node, errors| {
        let read = DirectoryReading::read_spanned(node, errors);
        let directories = Directory::flattened(read, &RelativePath::root(), &AddonMeta::default());
        reading.group.directories.extend(directories);
    }),
    ChildNode::of::<Target>(|reading, node, errors| {
        reading
            .group
            .targets
            .push(Target::read_spanned(node, errors));
    }),
    ChildNode::maybe::<Addon>(|reading, node, errors| {
        let addon = Addon::read_spanned(node, errors);
        reading.outside_any_folder.addons.extend(addon);
    }),
    ChildNode::of::<Package>(|reading, node, errors| {
        let package = Package::read_spanned(node, errors);
        reading.outside_any_folder.packages.push(package);
    }),
    ChildNode::maybe::<Platform>(|reading, node, errors| {
        let platform = Platform::read_spanned(node, errors);
        reading.group.platforms.extend(platform);
    }),
    ChildNode::maybe::<Include>(|reading, node, errors| {
        let include = Include::read_spanned(node, errors);
        reading.group.includes.extend(include);
    }),
    ChildNode::of::<TargetMeta>(|reading, node, errors| {
        reading
            .group
            .meta
            .extend(&TargetMeta::read_node(node, errors));
    }),
];

impl KdlRead for Group {
    fn read(reader: &mut Reader) -> Self {
        let label = reader.argument(&LABEL);

        Self {
            label,
            ..Self::read_contents(reader)
        }
    }
}

impl Group {
    pub(super) fn read_contents(reader: &mut Reader) -> Self {
        let mut reading = GroupReading::default();
        reader.required_children("group must have children");
        let span = reader.span();
        reader.children_by(&mut reading, GROUP_CHILDREN);

        let GroupReading {
            mut group,
            outside_any_folder,
        } = reading;

        if !outside_any_folder.is_empty() {
            group
                .directories
                .push(Spanned::new(outside_any_folder, span));
        }

        group
    }
}
