use mcman_api::maven::PublishedFile;
use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{download::DownloadAddon, install::InstallKind},
    package::{
        artifact::PackageArtifact,
        build::{
            steps::{execute::ExecuteStep, BuildStep},
            PackageBuild,
        },
        recipe::BuildRecipe,
        source::{download::Download, text::TextInput, PinnedInput},
        ResolvedPackage,
    },
};
use mcman_output::TaskHandle;
use mcman_store::StoredObject;

use crate::{
    context::AppContext,
    resolve::{FetchedThisRun, ProviderError},
};

const SERVER_FOLDER: &str = "server";
const GAME_FOLDER: &str = "client";
const INSTALLED_IN_GAME_FOLDER: [&str; 2] = ["versions", "libraries"];

pub async fn pin_installer(
    ctx: &AppContext,
    installer: PublishedFile,
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<(Download, StoredObject), ProviderError> {
    let request = DownloadAddon {
        url: installer.url,
        path: RelativePath::parse(&installer.file_name)?,
        checksums: Some(installer.checksums),
        size: None,
    };

    this_run.fetch_download(ctx, &request, parent).await
}

pub fn package_from_installer(
    installer: Download,
    install: InstallKind,
) -> Result<ResolvedPackage, ProviderError> {
    let (folder, flags) = match install {
        InstallKind::Server => (SERVER_FOLDER, vec!["--installServer"]),
        // Without the folder the installer installs into the user's own `.minecraft`.
        InstallKind::Client => (GAME_FOLDER, vec!["--installClient", "."]),
    };
    let folder = RelativePath::parse(folder)?;

    let mut arguments = vec!["-jar".to_owned(), format!("../{}", installer.path)];
    arguments.extend(flags.into_iter().map(str::to_owned));
    // Installers from before Forge's 2.0 installer take no folder after `--installServer` and
    // always install into the folder they are run from.
    let mut run_installer = ExecuteStep::new("java", arguments);
    run_installer.directory = folder.clone();

    let mut inputs = vec![PinnedInput::Download(installer)];
    let artifacts = match install {
        InstallKind::Server => vec![PackageArtifact {
            from: folder,
            to: Some(RelativePath::root()),
        }],
        InstallKind::Client => {
            // The installers refuse to install into a folder with no launcher profile file.
            inputs.push(PinnedInput::Text(TextInput {
                path: folder.join(&RelativePath::parse("launcher_profiles.json")?),
                contents: "{\"profiles\":{}}".to_owned(),
            }));

            let mut artifacts = Vec::new();
            for installed in INSTALLED_IN_GAME_FOLDER {
                let installed = RelativePath::parse(installed)?;
                artifacts.push(PackageArtifact {
                    from: folder.join(&installed),
                    to: Some(installed),
                });
            }
            artifacts
        }
    };

    Ok(ResolvedPackage {
        inputs,
        recipe: BuildRecipe {
            build: Some(PackageBuild {
                steps: vec![BuildStep::Execute(run_installer)],
            }),
            artifacts,
        },
        ..ResolvedPackage::default()
    })
}
