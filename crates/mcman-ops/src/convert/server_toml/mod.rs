use std::path::{Path, PathBuf, MAIN_SEPARATOR};

use mcman_api::mojang::MojangClient;
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{download::DownloadAddon, folder::FolderAddon, AddonMeta, AddonSource},
    platform::Platform,
};
use mcman_types::Side;
use miette::{miette, Context, IntoDiagnostic, Result};

use crate::{
    context::AppContext,
    project::{ManifestEntry, NewManifest},
};

mod downloads;
mod format;
mod mapping;
mod software;

use format::{Jar, ServerToml, Software};

const SERVER_TOML: &str = "server.toml";
const NETWORK_TOML: &str = "network.toml";

pub(super) struct OldServer {
    folder: PathBuf,
    toml: ServerToml,
}

impl OldServer {
    pub fn server_toml_at(path: &Path) -> Option<PathBuf> {
        let file = if path.is_dir() {
            path.join(SERVER_TOML)
        } else {
            path.to_owned()
        };
        let is_named_so = file.file_name().is_some_and(|name| name == SERVER_TOML);

        (is_named_so && file.is_file()).then_some(file)
    }

    pub fn is_network(path: &Path) -> bool {
        path.join(NETWORK_TOML).is_file()
            || path.file_name().is_some_and(|name| name == NETWORK_TOML)
    }

    pub fn read(server_toml: &Path) -> Result<Self> {
        let server_toml = std::path::absolute(server_toml).into_diagnostic()?;
        let unreadable = || format!("could not read `{}`", server_toml.display());
        let text = std::fs::read_to_string(&server_toml)
            .into_diagnostic()
            .wrap_err_with(unreadable)?;
        let toml = toml::from_str(&text)
            .into_diagnostic()
            .wrap_err_with(unreadable)?;
        let folder = server_toml.parent().unwrap_or(Path::new("/")).to_owned();

        Ok(Self { folder, toml })
    }

    pub fn unmapped(&self) -> Vec<String> {
        let network = self
            .folder
            .ancestors()
            .any(|above| above.join(NETWORK_TOML).is_file())
            .then(|| NETWORK_TOML.to_owned());

        self.toml
            .unmapped_fields()
            .into_iter()
            .chain(network)
            .collect()
    }

    pub async fn into_manifest(
        self,
        ctx: &AppContext,
        manifest_folder: &Path,
    ) -> Result<NewManifest> {
        let config = self.config_entry(manifest_folder);
        let is_vanilla = matches!(self.toml.jar, Jar::Software(Software::Vanilla));
        let mut manifest = NewManifest::try_from(self.toml)?;
        manifest.entries.extend(config);
        if is_vanilla {
            let minecraft = Platform::minecraft_version(&manifest.platforms);
            let jar = ManifestEntry::vanilla_server_jar(ctx, minecraft).await?;
            manifest.entries.push(jar);
        }

        Ok(manifest)
    }

    fn config_entry(&self, manifest_folder: &Path) -> Option<ManifestEntry> {
        let config = self.folder.join("config");
        if !config.is_dir() {
            return None;
        }
        let from = pathdiff::diff_paths(
            path_clean::clean(&config),
            path_clean::clean(manifest_folder),
        )
        .unwrap_or(config);
        let from = from.to_string_lossy().replace(MAIN_SEPARATOR, "/");

        Some(ManifestEntry {
            directory: RelativePath::root(),
            side: Side::Both,
            meta: AddonMeta {
                overwrite: Some(true),
                ..AddonMeta::default()
            },
            source: AddonSource::Folder(FolderAddon { from: from.into() }),
        })
    }
}

impl ManifestEntry {
    async fn vanilla_server_jar(ctx: &AppContext, minecraft: Option<&str>) -> Result<Self> {
        let mojang = MojangClient::new(ctx.http.clone());
        let manifest = mojang.version_manifest().await?;
        let wanted = minecraft.unwrap_or(&manifest.latest.release);
        let version = manifest
            .find(wanted)
            .ok_or_else(|| miette!("there is no Minecraft {wanted}"))?;
        let server = mojang
            .version_details(version)
            .await?
            .downloads
            .server
            .ok_or_else(|| miette!("Minecraft {wanted} has no server jar"))?;
        let checksums = Checksums::new(ChecksumAlgorithm::Sha1, server.sha1).into_diagnostic()?;

        Ok(Self {
            directory: RelativePath::root(),
            side: Side::Server,
            meta: AddonMeta::default(),
            source: AddonSource::Download(DownloadAddon {
                url: server.url,
                path: RelativePath::parse("server.jar").into_diagnostic()?,
                checksums: Some(checksums),
                size: Some(server.size),
            }),
        })
    }
}
