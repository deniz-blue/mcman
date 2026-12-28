use std::path::{Path, PathBuf};

use clap::Args;
use mcman_io::fs::{create_parent, write_atomically};
use mcman_mmc::{LoaderVersion, NewInstance, Patch};
use mcman_types::ModLoader;
use miette::Result;
use serde_json::json;

const UNSUP_UID: &str = "com.unascribed.unsup";

#[derive(Debug, Args)]
pub struct InitMmcArgs {
    /// Instance folder
    pub folder: PathBuf,

    /// Instance name [default: folder name]
    #[arg(long)]
    pub name: Option<String>,

    /// Minecraft version
    #[arg(long)]
    pub minecraft: String,

    #[command(flatten)]
    pub loader: LoaderArgs,

    #[command(flatten)]
    pub unsup: UnsupArgs,
}

#[derive(Debug, Args)]
#[group(multiple = false)]
pub struct LoaderArgs {
    /// NeoForge version
    #[arg(long)]
    pub neoforge: Option<String>,

    /// Forge version
    #[arg(long)]
    pub forge: Option<String>,

    /// Fabric loader version
    #[arg(long)]
    pub fabric: Option<String>,

    /// Quilt loader version
    #[arg(long)]
    pub quilt: Option<String>,
}

#[derive(Debug, Args)]
pub struct UnsupArgs {
    /// packwiz pack.toml URL to update from
    #[arg(long, requires = "unsup_version")]
    pub unsup: Option<String>,

    /// unsup version
    #[arg(long, requires = "unsup")]
    pub unsup_version: Option<String>,
}

impl LoaderArgs {
    fn loader_version(&self) -> Option<LoaderVersion> {
        [
            (ModLoader::NeoForge, &self.neoforge),
            (ModLoader::Forge, &self.forge),
            (ModLoader::Fabric, &self.fabric),
            (ModLoader::Quilt, &self.quilt),
        ]
        .into_iter()
        .find_map(|(loader, version)| {
            let version = version.clone()?;

            Some(LoaderVersion { loader, version })
        })
    }
}

impl UnsupArgs {
    fn pack_and_version(&self) -> Option<(&str, &str)> {
        Some((self.unsup.as_deref()?, self.unsup_version.as_deref()?))
    }
}

impl InitMmcArgs {
    pub async fn run(self) -> Result<()> {
        let name = match &self.name {
            Some(name) => name.clone(),
            None => folder_name(&self.folder),
        };
        let unsup = self.unsup.pack_and_version();
        let instance = NewInstance {
            name,
            minecraft: self.minecraft.clone(),
            loader: self.loader.loader_version(),
            patches: unsup
                .iter()
                .map(|(_, version)| unsup_patch(version))
                .collect(),
        };
        for path in instance.write_to(&self.folder).await? {
            report_written(&path);
        }

        if let Some((pack, _)) = unsup {
            let path = self.folder.join(".minecraft/unsup.ini");
            create_parent(&path).await?;
            write_atomically(&path, unsup_config(pack).as_bytes()).await?;
            report_written(&path);
        }

        Ok(())
    }
}

fn report_written(path: &Path) {
    println!("wrote {}", path.display());
}

fn folder_name(folder: &Path) -> String {
    folder
        .file_name()
        .unwrap_or(folder.as_os_str())
        .to_string_lossy()
        .into_owned()
}

fn unsup_patch(version: &str) -> Patch {
    Patch {
        uid: UNSUP_UID.to_owned(),
        name: "unsup".to_owned(),
        version: version.to_owned(),
        content: json!({
            "formatVersion": 1,
            "name": "unsup",
            "uid": UNSUP_UID,
            "version": version,
            // unsup is published to this Maven repository only.
            "+agents": [{
                "name": format!("com.unascribed:unsup:{version}"),
                "url": "https://repo.sleeping.town",
            }],
        }),
    }
}

fn unsup_config(pack: &str) -> String {
    format!("version=1\nsource_format=packwiz\nsource={pack}\npreset=minecraft\n")
}
