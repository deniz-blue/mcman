use std::path::{Path, PathBuf};

use mcman_io::fs::{create_parent, write_atomically};
use serde_json::{json, Value};

use crate::{
    config::{settings_text, Settings},
    MmcError,
};

pub(crate) const INSTANCE_CONFIG: &str = "instance.cfg";
const COMPONENTS_FILE: &str = "mmc-pack.json";
const MINECRAFT_UID: &str = "net.minecraft";
const UPDATERS: [&str; 2] = ["unsup", "packwiz-installer"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loader {
    NeoForge,
    Forge,
    Fabric,
    Quilt,
}

impl Loader {
    pub const ALL: [Self; 4] = [Self::NeoForge, Self::Forge, Self::Fabric, Self::Quilt];

    pub fn component_uid(self) -> &'static str {
        match self {
            Self::NeoForge => "net.neoforged",
            Self::Forge => "net.minecraftforge",
            Self::Fabric => "net.fabricmc.fabric-loader",
            Self::Quilt => "org.quiltmc.quilt-loader",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::NeoForge => "NeoForge",
            Self::Forge => "Forge",
            Self::Fabric => "Fabric",
            Self::Quilt => "Quilt",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoaderVersion {
    pub loader: Loader,
    pub version: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instance {
    pub folder: PathBuf,
    pub name: String,
    pub minecraft: Option<String>,
    pub loader: Option<LoaderVersion>,
}

impl Instance {
    pub fn read(folder: &Path) -> Result<Self, MmcError> {
        let Some(settings) = Settings::read(&folder.join(INSTANCE_CONFIG))? else {
            return Err(MmcError::NotAnInstance {
                folder: folder.to_owned(),
            });
        };
        let components = components_of(folder);
        let version_of = |uid: &str| {
            let component = components
                .iter()
                .find(|component| component["uid"] == uid)?;

            component["version"]
                .as_str()
                .or_else(|| component["cachedVersion"].as_str())
                .map(str::to_owned)
        };

        let mut instance = Self {
            folder: folder.to_owned(),
            name: String::new(),
            minecraft: version_of(MINECRAFT_UID),
            loader: Loader::ALL.into_iter().find_map(|loader| {
                let version = version_of(loader.component_uid())?;

                Some(LoaderVersion { loader, version })
            }),
        };
        instance.name = match settings.get("name") {
            Some(name) => name.to_owned(),
            None => instance.id().to_owned(),
        };

        Ok(instance)
    }

    pub fn id(&self) -> &str {
        self.folder
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
    }

    // Prism writes `lastLaunchTime` here right before it tells Java to start the game.
    pub(crate) fn last_launch(&self) -> Result<Option<String>, MmcError> {
        let settings = Settings::read(&self.folder.join(INSTANCE_CONFIG))?;

        Ok(settings.and_then(|settings| settings.get("lastLaunchTime").map(str::to_owned)))
    }

    pub fn updates_from_a_pack(&self) -> Result<bool, MmcError> {
        let settings = Settings::read(&self.folder.join(INSTANCE_CONFIG))?;
        let setting = |key| settings.as_ref().and_then(|settings| settings.get(key));
        let is_an_updater = |text: &str| {
            let text = text.to_lowercase();

            UPDATERS.iter().any(|updater| text.contains(updater))
        };
        let started_by_one = ["PreLaunchCommand", "JvmArgs"]
            .into_iter()
            .filter_map(setting)
            .any(is_an_updater);
        let has_one_as_a_component = components_of(&self.folder)
            .iter()
            .filter_map(|component| component["uid"].as_str())
            .any(is_an_updater);

        Ok(setting("ManagedPack") == Some("true") || started_by_one || has_one_as_a_component)
    }

    pub fn game_folder(&self) -> PathBuf {
        let plain = self.folder.join("minecraft");
        let dotted = self.folder.join(".minecraft");

        match dotted.exists() && !plain.exists() {
            true => dotted,
            false => plain,
        }
    }
}

fn components_of(folder: &Path) -> Vec<Value> {
    std::fs::read(folder.join(COMPONENTS_FILE))
        .ok()
        .and_then(|text| serde_json::from_slice::<Value>(&text).ok())
        .and_then(|mut pack| match pack["components"].take() {
            Value::Array(components) => Some(components),
            _ => None,
        })
        .unwrap_or_default()
}

#[derive(Clone, Debug)]
pub struct NewInstance {
    pub name: String,
    pub minecraft: String,
    pub loader: Option<LoaderVersion>,
    pub patches: Vec<Patch>,
}

#[derive(Clone, Debug)]
pub struct Patch {
    pub uid: String,
    pub name: String,
    pub version: String,
    pub content: Value,
}

impl NewInstance {
    pub async fn write_to(&self, folder: &Path) -> Result<Vec<PathBuf>, MmcError> {
        if folder.join(INSTANCE_CONFIG).exists() {
            return Err(MmcError::InstanceExists {
                folder: folder.to_owned(),
            });
        }

        let mut components =
            vec![json!({ "uid": MINECRAFT_UID, "version": self.minecraft, "important": true })];
        if let Some(LoaderVersion { loader, version }) = &self.loader {
            components.push(json!({ "uid": loader.component_uid(), "version": version }));
        }
        let mut files = Vec::new();
        for patch in &self.patches {
            components.push(
                json!({ "uid": patch.uid, "version": patch.version, "cachedName": patch.name }),
            );
            files.push((
                format!("patches/{}.json", patch.uid),
                pretty(&patch.content),
            ));
        }
        files.push((
            COMPONENTS_FILE.to_owned(),
            pretty(&json!({ "formatVersion": 1, "components": components })),
        ));
        files.push((
            INSTANCE_CONFIG.to_owned(),
            settings_text(&[
                ("ConfigVersion", "1.3"),
                ("InstanceType", "OneSix"),
                ("name", &self.name),
            ]),
        ));

        let mut written = Vec::new();
        for (file, content) in files {
            let path = folder.join(file);
            create_parent(&path).await?;
            write_atomically(&path, content.as_bytes()).await?;
            written.push(path);
        }

        Ok(written)
    }
}

fn pretty(value: &Value) -> String {
    format!("{value:#}\n")
}
