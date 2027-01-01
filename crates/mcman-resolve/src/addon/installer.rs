use mcman_api::maven::PublishedFile;
use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{download::DownloadAddon, install::InstallKind, AddonSource},
    lockfile::{Entry, File},
    package::build::{
        steps::{execute::ExecuteStep, BuildStep},
        PackageBuild,
    },
};
use mcman_store::StoredObject;

use crate::{
    addon::{AddonBuild, ResolveContext, ResolvedAddon},
    error::ProviderError,
};

const SERVER_FOLDER: &str = "server";
const GAME_FOLDER: &str = "client";
const INSTALLED_IN_GAME_FOLDER: [&str; 2] = ["versions", "libraries"];
const LAUNCHER_PROFILE: &str = "launcher_profiles.json";

impl ResolveContext<'_> {
    pub async fn pin_installer(
        &self,
        installer: PublishedFile,
    ) -> Result<(DownloadAddon, StoredObject), ProviderError> {
        let request = DownloadAddon {
            url: installer.url,
            path: RelativePath::parse(&installer.file_name)?,
            checksums: Some(installer.checksums),
            size: None,
        };

        self.this_run
            .fetch_download(self.app, &request, self.parent)
            .await
    }
}

pub fn installed_by(
    addon: AddonSource,
    installer: &DownloadAddon,
    install: InstallKind,
) -> Result<ResolvedAddon, ProviderError> {
    let folder = folder_of(install)?;
    let output = match install {
        InstallKind::Server => vec![File::copied(folder, RelativePath::root())],
        InstallKind::Client => INSTALLED_IN_GAME_FOLDER
            .into_iter()
            .map(|name| {
                let path = RelativePath::parse(name)?;

                Ok(File::copied(folder.join(&path), path))
            })
            .collect::<Result<_, ProviderError>>()?,
    };
    let mut resolved = ResolvedAddon::new(addon, output);
    resolved.entry = resolved.entry.with_input_download(installer);

    Ok(resolved)
}

pub fn installer_build(
    entry: &Entry,
    install: InstallKind,
) -> Result<Option<AddonBuild>, ProviderError> {
    let Some(installer) = entry.input_downloads().next() else {
        return Ok(None);
    };
    let flags = match install {
        InstallKind::Server => vec!["--installServer"],
        // Without the folder the installer installs into the user's own `.minecraft`.
        InstallKind::Client => vec!["--installClient", "."],
    };
    let folder = folder_of(install)?;

    let mut arguments = vec!["-jar".to_owned(), format!("../{}", installer.path)];
    arguments.extend(flags.into_iter().map(str::to_owned));
    // Installers from before Forge's 2.0 installer take no folder after `--installServer` and
    // always install into the folder they are run from.
    let mut run_installer = ExecuteStep::new("java", arguments);
    run_installer.directory = folder.clone();

    // The installers refuse to install into a folder with no launcher profile file.
    let launcher_profile = match install {
        InstallKind::Server => None,
        InstallKind::Client => Some(folder.join(&RelativePath::parse(LAUNCHER_PROFILE)?)),
    };

    Ok(Some(AddonBuild {
        steps: PackageBuild {
            steps: vec![BuildStep::Execute(run_installer)],
        },
        launcher_profile,
    }))
}

fn folder_of(install: InstallKind) -> Result<RelativePath, ProviderError> {
    let folder = match install {
        InstallKind::Server => SERVER_FOLDER,
        InstallKind::Client => GAME_FOLDER,
    };

    Ok(RelativePath::parse(folder)?)
}
