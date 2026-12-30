use mcman_io::relative_path::RelativePath;
use mcman_kdl::{
    ChildNode, EntryDescription, Errors, KdlMaybeRead, KdlNamedNode, KdlNode, KdlRead, Reader,
    Spanned, ValueKind,
};

use crate::{
    addons::{Addon, AddonMeta},
    manifest::{
        directory::DirectoryReading, Directory, Include, Line, Package, Target, TargetMeta,
    },
    platform::Platform,
};

const LABEL: EntryDescription = EntryDescription::new("label", ValueKind::Text, "Group name");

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
    const MEANING: &'static str = "Define boundaries for targets";
}

#[derive(Default)]
struct GroupReading {
    group: Group,
    folders: Vec<Spanned<DirectoryReading>>,
    outside_any_folder: Directory,
    metas: Vec<TargetMeta>,
}

const GROUP_CHILDREN: &[ChildNode<GroupReading>] = &[
    ChildNode::of::<Group>(|reading, node, errors| {
        let subgroup = Group::read_spanned(node, errors);
        reading.group.subgroups.push(subgroup);
    }),
    ChildNode::of::<DirectoryReading>(|reading, node, errors| {
        let folder = DirectoryReading::read_spanned(node, errors);
        reading.folders.push(folder);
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
        reading.metas.push(TargetMeta::read_node(node, errors));
    }),
];

impl GroupReading {
    fn into_line(self) -> Option<Line> {
        let Self {
            group:
                Group {
                    label: _,
                    platforms,
                    includes,
                    directories: _,
                    targets,
                    subgroups,
                    meta: _,
                },
            folders,
            outside_any_folder:
                Directory {
                    path: _,
                    addons,
                    packages,
                },
            metas,
        } = self;

        let groups = subgroups
            .into_iter()
            .map(|found| Line::Group(found.value.label));
        let directories = folders.into_iter().map(|found| found.value.into_line());
        let uses = addons.into_iter().map(|found| Line::Use(found.value));
        let packages = packages.into_iter().map(|found| Line::Package(found.value));
        let platforms = platforms
            .into_iter()
            .map(|found| Line::Platform(found.value));
        let includes = includes.into_iter().map(|found| Line::Include(found.value));
        let targets = targets.into_iter().map(|found| Line::Target(found.value));

        groups
            .chain(directories)
            .chain(uses)
            .chain(packages)
            .chain(platforms)
            .chain(includes)
            .chain(targets)
            .chain(metas.into_iter().map(Line::Meta))
            .next()
    }
}

pub(super) fn line_of(node: &KdlNode) -> Option<Line> {
    let name = node.name().value();
    let child = GROUP_CHILDREN.iter().find(|child| child.name == name)?;
    let mut own = node.clone();

    if [Group::NODE_NAME, Directory::NODE_NAME].contains(&name) {
        own.clear_children();
    }

    let mut reading = GroupReading::default();
    (child.read)(&mut reading, &own, &mut Errors::default());

    reading.into_line()
}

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
    pub fn platforms_below(&self) -> Vec<Platform> {
        let own = self.platforms.iter().map(|found| found.value.clone());
        let nested = self
            .subgroups
            .iter()
            .flat_map(|subgroup| subgroup.value.platforms_below());

        own.chain(nested).collect()
    }

    pub(super) fn read_contents(reader: &mut Reader) -> Self {
        let mut reading = GroupReading::default();
        reader.required_children("group must have children");
        let span = reader.span();
        reader.children_by(&mut reading, GROUP_CHILDREN);

        let GroupReading {
            mut group,
            folders,
            outside_any_folder,
            metas,
        } = reading;

        for folder in folders {
            let directories =
                Directory::flattened(folder, &RelativePath::root(), &AddonMeta::default());
            group.directories.extend(directories);
        }

        for meta in &metas {
            group.meta.extend(meta);
        }

        if !outside_any_folder.is_empty() {
            group
                .directories
                .push(Spanned::new(outside_any_folder, span));
        }

        group
    }
}
