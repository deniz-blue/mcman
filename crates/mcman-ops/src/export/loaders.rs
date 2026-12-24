use std::collections::BTreeMap;

use mcman_model::platform::{
    fabric::FabricPlatform, forge::ForgePlatform, minecraft::MinecraftPlatform,
    neoforge::NeoForgePlatform, quilt::QuiltPlatform, Platform,
};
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
        let (name, version) = match platform {
            Platform::Minecraft(minecraft) => ("minecraft".to_owned(), minecraft.version.clone()),
            Platform::Fabric(fabric) => (loader("fabric"), fabric.loader.clone()),
            Platform::Quilt(quilt) => (loader("quilt"), quilt.loader.clone()),
            Platform::NeoForge(neoforge) => ("neoforge".to_owned(), neoforge.loader.clone()),
            Platform::Forge(forge) => ("forge".to_owned(), forge.loader.clone()),
            Platform::Bukkit(_)
            | Platform::Spigot(_)
            | Platform::Paper(_)
            | Platform::Purpur(_)
            | Platform::Folia(_)
            | Platform::Sponge(_)
            | Platform::Velocity(_)
            | Platform::BungeeCord(_) => {
                bail!("{pack} has no place for `{}`", platform.type_name())
            }
        };

        let Some(version) = version else {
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
        let version = Some(version.clone());
        let platform = match name.as_str() {
            "minecraft" => Platform::Minecraft(MinecraftPlatform { version }),
            "fabric" | "fabric-loader" => Platform::Fabric(FabricPlatform { loader: version }),
            "quilt" | "quilt-loader" => Platform::Quilt(QuiltPlatform { loader: version }),
            "neoforge" => Platform::NeoForge(NeoForgePlatform { loader: version }),
            "forge" => Platform::Forge(ForgePlatform { loader: version }),
            _ => bail!("the pack needs `{name}`, which is not a platform mcman knows"),
        };

        match platform {
            Platform::Minecraft(_) => platforms.insert(0, platform),
            _ => platforms.push(platform),
        }
    }

    Ok(platforms)
}
