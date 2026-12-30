use mcman_io::relative_path::RelativePath;
use mcman_model::addons::{AddonMeta, AddonSource, PackageMeta};

pub(super) fn declared_meta(
    source: &AddonSource,
    file: &RelativePath,
    pack: &PackageMeta,
    project_title: Option<&str>,
) -> AddonMeta {
    let display_name_without_a_pack = project_title.or(file.file_stem());
    let name_without_a_pack = match source {
        AddonSource::Modrinth(addon) => Some(addon.id.as_str()),
        _ => file.file_stem(),
    };

    AddonMeta {
        side: pack.side.narrowed(),
        display_name: pack
            .display_name
            .clone()
            .filter(|name| Some(name.as_str()) != display_name_without_a_pack),
        metafile: pack
            .metafile
            .clone()
            .filter(|name| Some(name.as_str()) != name_without_a_pack),
        optional: pack.optional.clone(),
        ..AddonMeta::default()
    }
}
