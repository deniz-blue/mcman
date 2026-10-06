use std::collections::BTreeMap;

use miette::{bail, Result};

use crate::{modpack::PackFormat, platform::Platform};

pub(super) fn loader_versions(
    platforms: &[Platform],
    format: PackFormat,
) -> Result<BTreeMap<String, String>> {
    let pack = match format {
        PackFormat::Mrpack => "an mrpack",
        PackFormat::Packwiz => "a packwiz pack",
    };
    let loader = |name: &str| match format {
        PackFormat::Mrpack => format!("{name}-loader"),
        PackFormat::Packwiz => name.to_owned(),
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
