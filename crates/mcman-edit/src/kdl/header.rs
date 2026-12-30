use mcman_model::{
    manifest::{Group, Manifest},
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

fn header_of(name: String, platforms: Vec<Platform>, group: &Group) -> PackHeader {
    let mut header = PackHeader {
        name,
        platforms,
        ..PackHeader::default()
    };
    collect_header(group, &mut header);
    header.loaders = Platform::loaders(&header.platforms);

    header
}

fn collect_header(group: &Group, header: &mut PackHeader) {
    let declared = group.platforms.iter().map(|found| found.value.clone());
    header.platforms.extend(declared);
    let named = group
        .targets
        .iter()
        .filter(|target| !target.value.name.is_empty());
    header
        .targets
        .extend(named.map(|target| target.value.clone()));
    for subgroup in &group.subgroups {
        collect_header(&subgroup.value, header);
    }
}
