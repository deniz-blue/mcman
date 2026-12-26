use mcman_api::maven::PublishedFile;
use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::download::DownloadAddon,
    package::{
        artifact::PackageArtifact,
        build::{
            steps::{execute::ExecuteStep, BuildStep},
            PackageBuild,
        },
        recipe::BuildRecipe,
        source::PinnedInput,
        ResolvedPackage,
    },
};
use mcman_output::TaskHandle;

use crate::{
    context::AppContext,
    resolve::{FetchedThisRun, ProviderError},
};

const SERVER_FOLDER: &str = "server";

pub async fn package_from_installer(
    ctx: &AppContext,
    installer: PublishedFile,
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<ResolvedPackage, ProviderError> {
    let request = DownloadAddon {
        url: installer.url,
        path: RelativePath::parse(&installer.file_name)?,
        checksums: Some(installer.checksums),
        size: None,
    };
    let download = this_run.pin_download(ctx, &request, parent).await?;

    // Installers from before Forge's 2.0 installer take no folder after `--installServer` and
    // always install into the folder they are run from.
    let mut run_installer = ExecuteStep::new(
        "java",
        vec![
            "-jar".to_owned(),
            format!("../{}", installer.file_name),
            "--installServer".to_owned(),
        ],
    );
    run_installer.directory = RelativePath::parse(SERVER_FOLDER)?;

    Ok(ResolvedPackage {
        inputs: vec![PinnedInput::Download(download)],
        recipe: BuildRecipe {
            build: Some(PackageBuild {
                steps: vec![BuildStep::Execute(run_installer)],
            }),
            artifacts: vec![PackageArtifact {
                from: RelativePath::parse(SERVER_FOLDER)?,
                to: Some(RelativePath::root()),
            }],
        },
        ..ResolvedPackage::default()
    })
}
