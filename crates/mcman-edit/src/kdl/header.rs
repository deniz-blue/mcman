use mcman_model::{
    manifest::{Group, Manifest, Target},
    platform::Platform,
};

use crate::PackHeader;

pub fn header(text: &str, name: &str) -> PackHeader {
    let root = Manifest::read_text(text).manifest.root;
    let name = root.meta.pack_name(name).to_owned();

    header_of(name, Vec::new(), &root)
}

pub fn within(declared_above: &[Platform], group: &Group) -> PackHeader {
    header_of(String::new(), declared_above.to_vec(), group)
}

fn header_of(name: String, mut platforms: Vec<Platform>, group: &Group) -> PackHeader {
    platforms.extend(group.platforms_below());
    let mut targets = Vec::new();
    collect_targets(group, &mut targets);

    PackHeader {
        name,
        loaders: Platform::loaders(&platforms),
        platforms,
        targets,
    }
}

fn collect_targets(group: &Group, targets: &mut Vec<Target>) {
    let named = group
        .targets
        .iter()
        .filter(|target| !target.value.name.is_empty());
    targets.extend(named.map(|target| target.value.clone()));
    for subgroup in &group.subgroups {
        collect_targets(&subgroup.value, targets);
    }
}
