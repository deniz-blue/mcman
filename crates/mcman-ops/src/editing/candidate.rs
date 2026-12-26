use std::path::PathBuf;

use mcman_edit::entry_name;
use mcman_io::relative_path::RelativePath;
use mcman_model::addons::{
    curseforge::CurseForgeAddon, download::DownloadAddon, fabric::FabricLoaderAddon,
    file::FileAddon, folder::FolderAddon, forge::ForgeServerAddon, github::GitHubAddon,
    hangar::HangarAddon, maven::MavenAddon, modrinth::ModrinthAddon, neoforge::NeoForgeServerAddon,
    papermc::PaperMcAddon, spigot::SpigotAddon, AddonSource,
};
use mcman_types::Side;
use miette::{miette, IntoDiagnostic, Result};

use crate::editing::{ProjectKind, SourceKind};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Candidate {
    Modrinth {
        project: String,
        slug: String,
        version: Option<String>,
    },
    CurseForge {
        project_id: u64,
        slug: String,
        title: String,
        file: Option<String>,
    },
    Hangar {
        project: String,
        version: Option<String>,
    },
    Spigot {
        resource: String,
        title: String,
        version: Option<String>,
    },
    GitHub {
        repository: String,
        tag: Option<String>,
        asset: Option<String>,
    },
    Maven {
        group: String,
        artifact: String,
        repository: Option<String>,
        version: Option<String>,
    },
    Url {
        url: String,
    },
    File {
        path: String,
    },
    Folder {
        path: String,
    },
    PaperMc {
        project: String,
    },
    FabricLoader,
    NeoForgeServer,
    ForgeServer,
}

impl Candidate {
    pub fn source_kind(&self) -> SourceKind {
        match self {
            Self::Modrinth { .. } => SourceKind::Modrinth,
            Self::CurseForge { .. } => SourceKind::CurseForge,
            Self::Hangar { .. } => SourceKind::Hangar,
            Self::Spigot { .. } => SourceKind::Spigot,
            Self::GitHub { .. } => SourceKind::GitHub,
            Self::Maven { .. } => SourceKind::Maven,
            Self::Url { .. } => SourceKind::Url,
            Self::File { .. } => SourceKind::File,
            Self::Folder { .. } => SourceKind::Folder,
            Self::PaperMc { .. } => SourceKind::PaperMc,
            Self::FabricLoader => SourceKind::Fabric,
            Self::NeoForgeServer => SourceKind::NeoForge,
            Self::ForgeServer => SourceKind::Forge,
        }
    }

    pub fn install_folder(&self, kind: ProjectKind) -> &'static str {
        match self {
            Self::File { .. }
            | Self::Folder { .. }
            | Self::PaperMc { .. }
            | Self::FabricLoader
            | Self::NeoForgeServer
            | Self::ForgeServer => "",
            Self::Hangar { .. } | Self::Spigot { .. } => ProjectKind::Plugin.folder(),
            _ => kind.folder(),
        }
    }

    pub fn side(&self) -> Option<Side> {
        match self {
            Self::PaperMc { .. }
            | Self::FabricLoader
            | Self::NeoForgeServer
            | Self::ForgeServer => Some(Side::Server),
            _ => None,
        }
    }

    pub fn entry_name(&self) -> String {
        match self {
            Self::Modrinth { slug, .. } => slug.clone(),
            _ => self
                .addon_source()
                .map_or_else(|_| self.typed(), |source| entry_name(&source)),
        }
    }

    fn typed(&self) -> String {
        match self {
            Self::Url { url: typed } | Self::File { path: typed } => typed.clone(),
            _ => String::new(),
        }
    }

    pub fn title(&self) -> String {
        match self {
            Self::CurseForge { title, .. } | Self::Spigot { title, .. } => title.clone(),
            Self::GitHub { repository, .. } => repository
                .rsplit('/')
                .next()
                .unwrap_or(repository)
                .to_owned(),
            Self::Maven { artifact, .. } => artifact.clone(),
            Self::PaperMc { project } => project.clone(),
            Self::FabricLoader => "Fabric server".to_owned(),
            Self::NeoForgeServer => "NeoForge server".to_owned(),
            Self::ForgeServer => "Forge server".to_owned(),
            _ => self.entry_name(),
        }
    }

    pub fn addon_source(&self) -> Result<AddonSource> {
        Ok(match self.clone() {
            Self::Modrinth {
                project, version, ..
            } => AddonSource::Modrinth(ModrinthAddon {
                id: project,
                version,
                loader: None,
                files: Vec::new(),
            }),
            Self::CurseForge { slug, file, .. } => AddonSource::CurseForge(CurseForgeAddon {
                project: slug,
                version: file,
            }),
            Self::Hangar { project, version } => {
                AddonSource::Hangar(HangarAddon { project, version })
            }
            Self::Spigot {
                resource, version, ..
            } => AddonSource::Spigot(SpigotAddon { resource, version }),
            Self::GitHub {
                repository,
                tag,
                asset,
            } => AddonSource::GitHub(GitHubAddon {
                repository,
                tag,
                asset,
            }),
            Self::Maven {
                group,
                artifact,
                repository,
                version,
            } => AddonSource::Maven(MavenAddon {
                group,
                artifact,
                repository,
                version,
                classifier: None,
                extension: None,
            }),
            Self::Url { url } => {
                let path = DownloadAddon::file_name_of(&url)
                    .ok_or_else(|| miette!("that link does not end in a file name"))?;

                AddonSource::Download(DownloadAddon {
                    url,
                    path,
                    checksums: None,
                    size: None,
                })
            }
            Self::File { path } => {
                let from = PathBuf::from(&path);
                let name = from
                    .file_name()
                    .and_then(|name| name.to_str())
                    .ok_or_else(|| miette!("`{path}` has no file name"))?;

                AddonSource::File(FileAddon {
                    path: RelativePath::parse(name).into_diagnostic()?,
                    from,
                    url: None,
                })
            }
            Self::Folder { path } => AddonSource::Folder(FolderAddon { from: path.into() }),
            Self::PaperMc { project } => AddonSource::PaperMc(PaperMcAddon {
                project,
                version: None,
                build: None,
                channel: None,
            }),
            Self::FabricLoader => AddonSource::FabricLoader(FabricLoaderAddon {
                loader: None,
                installer: None,
            }),
            Self::NeoForgeServer => {
                AddonSource::NeoForgeServer(NeoForgeServerAddon { version: None })
            }
            Self::ForgeServer => AddonSource::ForgeServer(ForgeServerAddon { version: None }),
        })
    }
}
