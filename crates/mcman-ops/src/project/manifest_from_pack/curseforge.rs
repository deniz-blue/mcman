use mcman_api::curseforge::CurseForgeClass;
use mcman_model::addons::{curseforge::CurseForgeAddon, AddonSource};

use mcman_resolve::identified::IdentifiedFile;

pub(super) fn curseforge_addon(found: &IdentifiedFile) -> Option<AddonSource> {
    let IdentifiedFile::CurseForge {
        project: Some(project),
        file,
        ..
    } = found
    else {
        return None;
    };
    let is_mod = project.class_id == Some(CurseForgeClass::Mods);

    Some(AddonSource::CurseForge(CurseForgeAddon {
        project: if is_mod {
            project.slug.clone()
        } else {
            project.id.to_string()
        },
        version: Some(file.to_string()),
        channel: None,
    }))
}
