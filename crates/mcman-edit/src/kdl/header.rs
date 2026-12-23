use mcman_model::{
    manifest::{Group, Manifest},
    platform::Platform,
};

use crate::{PackHeader, TargetName};

pub fn header(text: &str, name: &str) -> PackHeader {
    let mut header = PackHeader {
        new_entries_are_pinned: true,
        name: name.to_owned(),
        ..PackHeader::default()
    };
    let root = Manifest::read_text(text).manifest.root;
    header.name = root.meta.pack_name(name).to_owned();
    collect_header(&root, &mut header);

    header
}

pub fn within(declared_above: &[Platform], group: &Group) -> PackHeader {
    let mut header = PackHeader {
        new_entries_are_pinned: true,
        ..PackHeader::default()
    };
    for platform in declared_above {
        add_platform(platform, &mut header);
    }
    collect_header(group, &mut header);

    header
}

fn collect_header(group: &Group, header: &mut PackHeader) {
    for platform in &group.platforms {
        add_platform(&platform.value, header);
    }
    let named = group
        .targets
        .iter()
        .filter(|target| !target.value.name.is_empty());
    header.targets.extend(named.map(|target| TargetName {
        name: target.value.name.clone(),
        kind: target.value.kind,
    }));
    for subgroup in &group.subgroups {
        collect_header(&subgroup.value, header);
    }
}

fn add_platform(platform: &Platform, header: &mut PackHeader) {
    match platform {
        Platform::Minecraft(minecraft) => {
            header.minecraft = header
                .minecraft
                .take()
                .or_else(|| minecraft.version.clone());
        }
        loader => {
            for accepted in loader.accepts() {
                if !header.loaders.iter().any(|known| known == accepted) {
                    header.loaders.push((*accepted).to_owned());
                }
            }
        }
    }
    header.platforms.push(platform.clone());
}
