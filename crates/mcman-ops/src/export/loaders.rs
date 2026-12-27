use std::collections::BTreeMap;

use mcman_model::platform::{Platform, PlatformKind};
use mcman_modpack::{packwiz::UNSUP_VERSION, PackFormat};
use miette::{bail, Result};

pub(super) fn loader_versions(
    platforms: &[Platform],
    format: PackFormat,
) -> Result<BTreeMap<String, String>> {
    let pack = match format {
        PackFormat::Mrpack => "an mrpack",
        PackFormat::Packwiz => "a packwiz pack",
        PackFormat::Packweave => "a packweave pack",
        PackFormat::CurseForge => "a CurseForge pack",
    };
    let loader = |name: &str| match format {
        PackFormat::Mrpack => format!("{name}-loader"),
        PackFormat::Packwiz | PackFormat::Packweave | PackFormat::CurseForge => name.to_owned(),
    };

    let mut versions = BTreeMap::new();

    for platform in platforms {
        let name = match platform.kind {
            PlatformKind::Fabric | PlatformKind::Quilt => loader(platform.type_name()),
            PlatformKind::Minecraft | PlatformKind::NeoForge | PlatformKind::Forge => {
                platform.type_name().to_owned()
            }
            _ => bail!("{pack} has no place for `{}`", platform.type_name()),
        };

        let Some(version) = platform.version.clone() else {
            bail!("`{}` needs a version to go in {pack}", platform.type_name());
        };

        versions.insert(name, version);
    }

    Ok(versions)
}

pub(crate) fn platforms_of_loader_versions(
    versions: &BTreeMap<String, String>,
) -> Result<Vec<Platform>> {
    let mut platforms = Vec::new();

    for (name, version) in versions {
        if name == UNSUP_VERSION {
            continue;
        }
        let kind = match name.as_str() {
            "minecraft" => PlatformKind::Minecraft,
            "fabric" | "fabric-loader" => PlatformKind::Fabric,
            "quilt" | "quilt-loader" => PlatformKind::Quilt,
            "neoforge" => PlatformKind::NeoForge,
            "forge" => PlatformKind::Forge,
            _ => bail!("the pack needs `{name}`, which is not a platform mcman knows"),
        };
        let platform = Platform {
            version: Some(version.clone()),
            ..Platform::unpinned(kind)
        };

        match kind {
            PlatformKind::Minecraft => platforms.insert(0, platform),
            _ => platforms.push(platform),
        }
    }

    Ok(platforms)
}
