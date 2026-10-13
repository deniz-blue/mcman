use std::path::{Path, PathBuf};

use clap::Args;
use mcman_io::fs::{create_parent, write_atomically};
use miette::{Diagnostic, Result};
use serde_json::{json, Value};
use thiserror::Error;

const INSTANCE_CONFIG: &str = "instance.cfg";
const UNSUP_UID: &str = "com.unascribed.unsup";

#[derive(Debug, Error, Diagnostic)]
#[error("`{}` is already an instance", .folder.display())]
#[diagnostic(code(mcman::instance_exists))]
struct InstanceExists {
    folder: PathBuf,
}

#[derive(Debug, Args)]
pub struct InitMmcArgs {
    /// Folder to write the instance to
    pub folder: PathBuf,

    /// Name shown in the launcher [default: the folder's name]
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
    /// Url of a packwiz pack.toml that unsup keeps the instance in sync with
    #[arg(long, requires = "unsup_version")]
    pub unsup: Option<String>,

    /// unsup version to load as a Java agent
    #[arg(long, requires = "unsup")]
    pub unsup_version: Option<String>,
}

impl LoaderArgs {
    fn component(&self) -> Option<Value> {
        let (uid, version) = [
            ("net.neoforged", &self.neoforge),
            ("net.minecraftforge", &self.forge),
            ("net.fabricmc.fabric-loader", &self.fabric),
            ("org.quiltmc.quilt-loader", &self.quilt),
        ]
        .into_iter()
        .find_map(|(uid, version)| Some((uid, version.as_ref()?)))?;

        Some(json!({ "uid": uid, "version": version }))
    }
}

impl UnsupArgs {
    fn pack_and_version(&self) -> Option<(&str, &str)> {
        Some((self.unsup.as_deref()?, self.unsup_version.as_deref()?))
    }
}

impl InitMmcArgs {
    pub async fn run(self) -> Result<()> {
        if self.folder.join(INSTANCE_CONFIG).exists() {
            return Err(InstanceExists {
                folder: self.folder,
            }
            .into());
        }

        let name = match &self.name {
            Some(name) => name.clone(),
            None => folder_name(&self.folder),
        };
        let unsup = self.unsup.pack_and_version();
        let mut components =
            vec![json!({ "uid": "net.minecraft", "version": self.minecraft, "important": true })];
        components.extend(self.loader.component());

        if let Some((pack, version)) = unsup {
            components.push(json!({ "uid": UNSUP_UID, "version": version, "cachedName": "unsup" }));
            self.write(
                &format!("patches/{UNSUP_UID}.json"),
                &pretty(&unsup_component(version)),
            )
            .await?;
            self.write(".minecraft/unsup.ini", &unsup_config(pack))
                .await?;
        }

        self.write(
            "mmc-pack.json",
            &pretty(&json!({ "formatVersion": 1, "components": components })),
        )
        .await?;
        self.write(
            INSTANCE_CONFIG,
            &format!("InstanceType=OneSix\nname={name}\n"),
        )
        .await?;

        Ok(())
    }

    async fn write(&self, file: &str, contents: &str) -> Result<()> {
        let path = self.folder.join(file);
        create_parent(&path).await?;
        write_atomically(&path, contents.as_bytes()).await?;
        println!("wrote {}", path.display());

        Ok(())
    }
}

fn folder_name(folder: &Path) -> String {
    folder
        .file_name()
        .unwrap_or(folder.as_os_str())
        .to_string_lossy()
        .into_owned()
}

fn pretty(value: &Value) -> String {
    format!("{value:#}\n")
}

fn unsup_component(version: &str) -> Value {
    json!({
        "formatVersion": 1,
        "name": "unsup",
        "uid": UNSUP_UID,
        "version": version,
        // unsup is published to this Maven repository only.
        "+agents": [{
            "name": format!("com.unascribed:unsup:{version}"),
            "url": "https://repo.sleeping.town",
        }],
    })
}

fn unsup_config(pack: &str) -> String {
    format!("version=1\nsource_format=packwiz\nsource={pack}\npreset=minecraft\n")
}
