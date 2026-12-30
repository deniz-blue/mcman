use std::{
    collections::HashSet,
    ffi::{OsStr, OsString},
    io::ErrorKind,
    path::{Path, PathBuf},
    process::Stdio,
};

use mcman_io::fs::FsError;
use tokio::process::Command;

use crate::{
    config::InstanceConfig,
    instance::INSTANCE_CONFIG,
    process::{resource_use_apart_from_games, ResourceUse},
    Instance, MmcError, NewInstance, PendingLaunch,
};

const PROGRAM: &str = "prismlauncher";
const DATA_FOLDER: &str = "PrismLauncher";
const LAUNCHER_CONFIG: &str = "prismlauncher.cfg";
const FLATPAK_ID: &str = "org.prismlauncher.PrismLauncher";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LauncherKind {
    Prism,
    PrismFlatpak,
}

#[derive(Clone, Debug)]
pub struct Launcher {
    pub kind: LauncherKind,
    pub data_folder: PathBuf,
    command: Option<Vec<OsString>>,
}

#[derive(Clone, Debug, Default)]
pub struct LauncherPlaces {
    pub home: Option<PathBuf>,
    pub user_data: Option<PathBuf>,
    pub data_folder_override: Option<PathBuf>,
    pub prism_program: Option<PathBuf>,
    pub flatpak_program: Option<PathBuf>,
}

impl LauncherPlaces {
    pub fn of_this_machine() -> Self {
        Self {
            home: dirs::home_dir(),
            user_data: dirs::data_dir(),
            data_folder_override: std::env::var_os("PRISMLAUNCHER_DATA_DIR")
                .filter(|folder| !folder.is_empty())
                .map(PathBuf::from),
            prism_program: which::which(PROGRAM).ok(),
            flatpak_program: which::which("flatpak").ok(),
        }
    }
}

impl Launcher {
    pub fn installed_in(places: &LauncherPlaces) -> Vec<Self> {
        let mut launchers = Vec::new();

        let data_folder = places.data_folder_override.clone().or_else(|| {
            let user_data = places.user_data.as_ref()?;

            Some(user_data.join(DATA_FOLDER))
        });
        if let Some(data_folder) = data_folder {
            let command = places
                .prism_program
                .as_ref()
                .map(|program| vec![program.into()]);
            if command.is_some() || data_folder.is_dir() {
                launchers.push(Self {
                    kind: LauncherKind::Prism,
                    data_folder,
                    command,
                });
            }
        }

        if let Some(home) = &places.home {
            let data_folder = home
                .join(".var/app")
                .join(FLATPAK_ID)
                .join("data")
                .join(DATA_FOLDER);
            if data_folder.is_dir() {
                let command = places
                    .flatpak_program
                    .as_ref()
                    .map(|flatpak| vec![flatpak.into(), "run".into(), FLATPAK_ID.into()]);
                launchers.push(Self {
                    kind: LauncherKind::PrismFlatpak,
                    data_folder,
                    command,
                });
            }
        }

        launchers
    }

    pub fn with_data_folder(program: impl Into<OsString>, data_folder: impl Into<PathBuf>) -> Self {
        let data_folder = data_folder.into();
        let command = vec![program.into(), "--dir".into(), data_folder.clone().into()];

        Self {
            kind: LauncherKind::Prism,
            data_folder,
            command: Some(command),
        }
    }

    pub fn instance_folders(&self) -> Result<Vec<PathBuf>, MmcError> {
        let settings = InstanceConfig::read(&self.data_folder.join(LAUNCHER_CONFIG))?;
        let setting = |key| settings.as_ref().and_then(|settings| settings.get(key));

        let first = setting("InstanceDir")
            .filter(|folder| !folder.is_empty())
            .unwrap_or("instances");
        let others: Vec<String> = setting("AdditionalInstanceDirs")
            .and_then(|list| serde_json::from_str(list).ok())
            .unwrap_or_default();

        let mut folders: Vec<PathBuf> = Vec::new();
        for folder in std::iter::once(first).chain(others.iter().map(String::as_str)) {
            let folder = self.data_folder.join(folder);
            if !folder.as_os_str().is_empty() && !folders.contains(&folder) {
                folders.push(folder);
            }
        }

        Ok(folders)
    }

    pub fn instances(&self) -> Result<Vec<Instance>, MmcError> {
        let folders = self.instance_folders()?;
        let roots: Vec<PathBuf> = folders
            .iter()
            .filter_map(|folder| folder.canonicalize().ok())
            .collect();
        let mut ids = HashSet::new();
        let mut instances = Vec::new();

        for folder in &folders {
            let entries = match std::fs::read_dir(folder) {
                Ok(entries) => entries,
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                Err(error) => return Err(FsError::wrap("could not read", folder)(error).into()),
            };
            for entry in entries {
                let entry = entry.map_err(FsError::wrap("could not read", folder))?;
                let path = entry.path();
                if !path.join(INSTANCE_CONFIG).is_file() || links_into(&path, &roots) {
                    continue;
                }
                let Ok(instance) = Instance::read(&path) else {
                    continue;
                };
                if ids.insert(instance.id().to_owned()) {
                    instances.push(instance);
                }
            }
        }
        instances.sort_by_key(|instance| (instance.name.to_lowercase(), instance.folder.clone()));

        Ok(instances)
    }

    pub async fn create_instance(&self, new: &NewInstance) -> Result<Instance, MmcError> {
        let folders = self.instance_folders()?;
        let first = folders.first().unwrap_or(&self.data_folder);
        std::fs::create_dir_all(first).map_err(FsError::wrap("could not create", first))?;

        let wanted = safe_folder_name(&new.name);
        let mut number = 0;
        let folder = loop {
            let name = match number {
                0 => wanted.clone(),
                number => format!("{wanted}({number})"),
            };
            number += 1;
            if folders.iter().any(|folder| folder.join(&name).exists()) {
                continue;
            }

            let folder = first.join(name);
            match std::fs::create_dir(&folder) {
                Ok(()) => break folder,
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(FsError::wrap("could not create", folder)(error).into()),
            }
        };
        new.write_to(&folder).await?;

        Instance::read(&folder)
    }

    // Prism gets a game ready in its own process, downloads included, before Java is started.
    pub(crate) fn resource_use(&self) -> Result<Option<ResourceUse>, MmcError> {
        let Some(program) = self.command.as_deref().and_then(<[_]>::first) else {
            return Ok(None);
        };
        let program = Path::new(program);
        let (argument, name) = match self.kind {
            LauncherKind::Prism => (
                program.as_os_str(),
                program.file_stem().filter(|name| *name == PROGRAM),
            ),
            LauncherKind::PrismFlatpak => (OsStr::new(FLATPAK_ID), Some(OsStr::new(PROGRAM))),
        };

        resource_use_apart_from_games(|process| {
            let started_as = process.cmd().first().map(Path::new);
            let is_named = [process.exe(), started_as]
                .into_iter()
                .flatten()
                .any(|path| name.is_some() && path.file_stem() == name);

            is_named || process.cmd().iter().any(|given| given == argument)
        })
    }

    pub fn launch(&self, instance: &Instance) -> Result<PendingLaunch, MmcError> {
        let Some([program, arguments @ ..]) = self.command.as_deref() else {
            return Err(MmcError::NoProgram);
        };

        let pending = PendingLaunch::of(self, instance)?;
        let mut launch = Command::new(program);
        launch
            .args(arguments)
            .arg("--launch")
            .arg(instance.id())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(unix)]
        launch.process_group(0);
        launch.spawn().map_err(MmcError::Launch)?;

        Ok(pending)
    }
}

fn links_into(path: &Path, roots: &[PathBuf]) -> bool {
    path.is_symlink()
        && path
            .canonicalize()
            .is_ok_and(|target| roots.iter().any(|root| target.starts_with(root)))
}

fn safe_folder_name(wanted: &str) -> String {
    let options = sanitize_filename::Options {
        replacement: "-",
        ..sanitize_filename::Options::default()
    };
    // Java cannot load classes from a path with `!` in it.
    let name = sanitize_filename::sanitize_with_options(wanted, options).replace('!', "-");
    let name = name.trim_matches(['.', ' ']);

    if name.is_empty() {
        "instance".to_owned()
    } else {
        name.to_owned()
    }
}
