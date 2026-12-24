use std::collections::{BTreeMap, HashMap};

use mcman_api::{
    curseforge::{CurseForgeClient, CurseForgeMod, MODS_CLASS},
    modrinth::{ModrinthProjectId, ModrinthVersion, ModrinthVersionId},
};
use mcman_io::{
    location::Location,
    relative_path::{RelativePath, RelativePathError},
};
use mcman_kdl::{push_child, KdlNode, KdlWrite};
use mcman_model::{
    addons::{
        curseforge::CurseForgeAddon, download::DownloadAddon, file::FileAddon, folder::FolderAddon,
        modrinth::ModrinthAddon, Addon, AddonMeta, AddonSource, PackageMeta,
    },
    lockfile::PackageEntry,
    manifest::{
        CurseForgeInclude, EntryKind, Include, MrpackInclude, PackweaveInclude, PackwizInclude,
    },
    package::source::download::Download,
    platform::Platform,
};
use mcman_modpack::{packweave::MODPACK_JSON, packwiz::UNSUP_VERSION};
use mcman_output::TaskHandle;
use mcman_types::Side;
use miette::Result;

use crate::{
    context::AppContext,
    export::loaders::platforms_of_loader_versions,
    package_cache::{cache_package, ObjectFile},
    resolve::{
        addon::modrinth::loaders_for,
        fetch_projects,
        include::{read_pack_header, resolve_include, PackHeader},
        FetchedThisRun, IDS_PER_REQUEST,
    },
};

pub const LOOSE_FILES_FOLDERS: [&str; 3] = ["files", "client-files", "server-files"];

const MODRINTH_FILE_URL: &str = "https://cdn.modrinth.com/data/";

pub struct ManifestFromPack {
    pub manifest: String,
    pub loose_files: Vec<ObjectFile>,
}

struct PackEntry {
    directory: RelativePath,
    side: Side,
    meta: AddonMeta,
    source: AddonSource,
}

fn declared_meta(source: &AddonSource, file: &RelativePath, pack: &PackageMeta) -> AddonMeta {
    let name_without_a_pack = match source {
        AddonSource::Modrinth(addon) => Some(addon.id.as_str()),
        _ => file.file_stem(),
    };

    AddonMeta {
        metafile: pack
            .metafile
            .clone()
            .filter(|name| Some(name.as_str()) != name_without_a_pack),
        optional: pack.optional.clone(),
        ..AddonMeta::default()
    }
}

pub async fn manifest_from_pack(
    ctx: &AppContext,
    manifest: &Location,
    pack: &Location,
    parent: &TaskHandle,
) -> Result<ManifestFromPack> {
    let include = include_of(pack);
    let header = read_pack_header(ctx, manifest, &include).await?;
    let platforms = platforms_of_loader_versions(&header.loader_versions)?;
    let this_run = FetchedThisRun::default();
    let resolved = resolve_include(ctx, manifest, &include, Side::Both, &this_run, parent).await?;

    let mut downloads = Vec::new();
    let mut loose_files = Vec::new();
    let root = RelativePath::root();
    for package in &resolved.packages {
        match package.plain_downloads() {
            Some(files) => downloads.extend(
                files
                    .into_iter()
                    .map(|download| (download.clone(), package.meta.clone())),
            ),
            None => {
                let entry = PackageEntry {
                    id: package.id(),
                    kind: EntryKind::Include,
                    label: loose_files_folder(package.meta.side).to_owned(),
                    directory: &root,
                    package,
                };
                let files = cache_package(ctx, manifest, &entry, parent).await?;
                loose_files.extend(files.into_iter().map(|file| LooseFile {
                    side: package.meta.side,
                    file,
                }));
            }
        }
    }

    let on_modrinth = ModrinthFiles::fetch(ctx, &downloads, &platforms).await?;
    let on_curseforge = CurseForgeFiles::fetch(ctx, &downloads).await?;
    let entries: Vec<PackEntry> = downloads
        .iter()
        .map(|(download, pack)| {
            let source = on_curseforge
                .source_of(download)
                .unwrap_or_else(|| on_modrinth.source_of(download));

            PackEntry {
                directory: download.path.parent().unwrap_or_default(),
                side: pack.side,
                meta: declared_meta(&source, &download.path, pack),
                source,
            }
        })
        .collect();

    Ok(ManifestFromPack {
        manifest: write_manifest(&header, &include, &platforms, &entries, &loose_files),
        loose_files: loose_files
            .iter()
            .map(LooseFile::in_project)
            .collect::<Result<_, _>>()?,
    })
}

struct LooseFile {
    side: Side,
    file: ObjectFile,
}

impl LooseFile {
    fn in_project(&self) -> Result<ObjectFile, RelativePathError> {
        let folder = RelativePath::parse(loose_files_folder(self.side))?;

        Ok(self.file.in_directory(&folder))
    }
}

fn loose_files_folder(side: Side) -> &'static str {
    let [both, client, server] = LOOSE_FILES_FOLDERS;

    match side {
        Side::Both => both,
        Side::Client => client,
        Side::Server => server,
    }
}

fn include_of(pack: &Location) -> Include {
    let location = pack.clone();

    if pack.to_string().ends_with(".zip") {
        Include::CurseForge(CurseForgeInclude {
            location,
            checksums: None,
        })
    } else if pack.to_string().ends_with(".mrpack") {
        Include::Mrpack(MrpackInclude {
            location,
            checksums: None,
        })
    } else if pack.to_string().ends_with(MODPACK_JSON) {
        Include::Packweave(PackweaveInclude {
            location,
            checksums: None,
        })
    } else {
        Include::Packwiz(PackwizInclude {
            location,
            checksums: None,
        })
    }
}

struct CurseForgeFiles {
    projects: HashMap<u64, CurseForgeMod>,
}

impl CurseForgeFiles {
    async fn fetch(ctx: &AppContext, downloads: &[(Download, PackageMeta)]) -> Result<Self> {
        let ids: Vec<u64> = downloads
            .iter()
            .filter_map(|(download, _)| Some(download.curseforge?.project_id))
            .collect();
        let api_key = ctx.credentials.curseforge_api_key.as_ref();
        let Some(api_key) = api_key.filter(|_| !ids.is_empty()) else {
            return Ok(Self {
                projects: HashMap::new(),
            });
        };
        let client =
            CurseForgeClient::with_base_url(ctx.http.clone(), &ctx.api_urls.curseforge, api_key);
        let projects = client
            .mods(&ids)
            .await?
            .into_iter()
            .map(|project| (project.id, project))
            .collect();

        Ok(Self { projects })
    }

    fn source_of(&self, download: &Download) -> Option<AddonSource> {
        let origin = download.curseforge?;
        let project = self.projects.get(&origin.project_id)?;
        let is_mod = project.class_id == Some(MODS_CLASS);

        Some(AddonSource::CurseForge(CurseForgeAddon {
            project: match is_mod {
                true => project.slug.clone(),
                false => project.id.to_string(),
            },
            version: Some(origin.file_id.to_string()),
        }))
    }
}

struct ModrinthFiles {
    versions: HashMap<ModrinthVersionId, ModrinthVersion>,
    slugs: HashMap<ModrinthProjectId, String>,
    platform_loaders: Vec<String>,
}

impl ModrinthFiles {
    async fn fetch(
        ctx: &AppContext,
        downloads: &[(Download, PackageMeta)],
        platforms: &[Platform],
    ) -> Result<Self> {
        let client = ctx.modrinth();
        let ids: Vec<ModrinthVersionId> = downloads
            .iter()
            .filter_map(|(download, _)| version_in_url(&download.url))
            .collect();

        let mut versions = HashMap::new();
        for ids in ids.chunks(IDS_PER_REQUEST) {
            for version in client.versions_by_id(ids).await? {
                versions.insert(version.id.clone(), version);
            }
        }

        let mut projects: Vec<ModrinthProjectId> = versions
            .values()
            .map(|version| version.project_id.clone())
            .collect();
        projects.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        projects.dedup();

        let slugs = fetch_projects(&client, &projects)
            .await?
            .into_iter()
            .map(|project| (project.id, project.slug))
            .collect();

        Ok(Self {
            versions,
            slugs,
            platform_loaders: loaders_for(platforms),
        })
    }

    fn source_of(&self, download: &Download) -> AddonSource {
        let file_name = download.path.without_parent();

        match self.addon_of(download, &file_name) {
            Some(addon) => AddonSource::Modrinth(addon),
            None => AddonSource::Download(DownloadAddon {
                url: download.url.clone(),
                path: file_name,
                checksums: Some(download.checksums.clone()),
                size: download.size,
            }),
        }
    }

    fn addon_of(&self, download: &Download, file_name: &RelativePath) -> Option<ModrinthAddon> {
        let version = self.versions.get(&version_in_url(&download.url)?)?;
        let slug = self.slugs.get(&version.project_id)?;
        let is_primary_file = version.primary_file()?.filename == file_name.to_string();
        let first_loader = version.loaders.first()?;
        let runs_on_platform = version
            .loaders
            .iter()
            .any(|loader| self.platform_loaders.contains(loader));

        is_primary_file.then(|| ModrinthAddon {
            id: slug.clone(),
            version: Some(version.id.to_string()),
            loader: (!runs_on_platform).then(|| first_loader.clone()),
            files: Vec::new(),
        })
    }
}

fn version_in_url(url: &str) -> Option<ModrinthVersionId> {
    let mut parts = url.strip_prefix(MODRINTH_FILE_URL)?.split('/');
    let (_project, versions, version) = (parts.next()?, parts.next()?, parts.next()?);

    (versions == "versions").then(|| ModrinthVersionId(version.to_owned()))
}

fn write_manifest(
    header: &PackHeader,
    include: &Include,
    platforms: &[Platform],
    entries: &[PackEntry],
    loose_files: &[LooseFile],
) -> String {
    let mut sections: Vec<Vec<KdlNode>> = Vec::new();

    let mut meta = KdlNode::new("meta");
    meta.push(("name", header.name.as_str()));
    if let Some(version) = &header.version {
        meta.push(("version", version.as_str()));
    }
    if let Some(unsup) = header.loader_versions.get(UNSUP_VERSION) {
        meta.push((UNSUP_VERSION, unsup.as_str()));
    }
    sections.push(vec![meta]);
    sections.push(
        platforms
            .iter()
            .map(|platform| platform.to_kdl("platform"))
            .collect(),
    );

    let nodes_for = |side| {
        let mut nodes = directory_nodes(entries, side);
        nodes.extend(loose_file_nodes(loose_files, side));
        nodes
    };
    sections.push(nodes_for(Side::Both));

    for side in [Side::Client, Side::Server] {
        let inside = nodes_for(side);
        if inside.is_empty() {
            continue;
        }

        let mut directory = KdlNode::new("dir");
        directory.push(".");
        AddonMeta {
            side: Some(side),
            ..AddonMeta::default()
        }
        .write(&mut directory);
        for node in inside {
            push_child(&mut directory, node);
        }
        sections.push(vec![directory]);
    }

    let mut target = KdlNode::new("target");
    target.push("pack");
    target.push(("path", "./out/pack"));
    target.push(("type", include.type_name()));
    sections.push(vec![target]);

    sections
        .into_iter()
        .filter(|section| !section.is_empty())
        .map(|section| ManifestSection(section).to_kdl_str())
        .collect::<Vec<_>>()
        .join("\n")
}

struct ManifestSection(Vec<KdlNode>);

impl KdlWrite for ManifestSection {
    fn write(&self, node: &mut KdlNode) {
        for child in &self.0 {
            push_child(node, child.clone());
        }
    }
}

fn directory_nodes(entries: &[PackEntry], side: Side) -> Vec<KdlNode> {
    let mut by_directory: BTreeMap<&RelativePath, Vec<KdlNode>> = BTreeMap::new();

    for entry in entries.iter().filter(|entry| entry.side == side) {
        let addon = Addon {
            source: entry.source.clone(),
            meta: entry.meta.clone(),
        };
        by_directory
            .entry(&entry.directory)
            .or_default()
            .push(addon.to_kdl("use"));
    }

    by_directory
        .into_iter()
        .flat_map(|(directory, uses)| {
            in_directory(&directory.to_string(), directory.is_root(), uses)
        })
        .collect()
}

fn loose_file_nodes(files: &[LooseFile], side: Side) -> Vec<KdlNode> {
    let mut nodes = Vec::new();
    let mut folders: Vec<String> = Vec::new();
    let in_project = loose_files_folder(side);

    for loose in files.iter().filter(|loose| loose.side == side) {
        let file = &loose.file;
        let path = file.path.to_string();

        match path.split_once('/') {
            Some((folder, _)) if folders.iter().any(|seen| seen == folder) => {}
            Some((folder, _)) => {
                folders.push(folder.to_owned());
                let source = AddonSource::Folder(FolderAddon {
                    from: format!("./{in_project}/{folder}").into(),
                });
                nodes.extend(in_directory(folder, false, vec![use_of(source)]));
            }
            None => nodes.push(use_of(AddonSource::File(FileAddon {
                from: format!("./{in_project}/{path}").into(),
                path: file.path.clone(),
                url: None,
            }))),
        }
    }

    nodes
}

fn use_of(source: AddonSource) -> KdlNode {
    Addon {
        source,
        meta: AddonMeta::default(),
    }
    .to_kdl("use")
}

fn in_directory(directory: &str, is_root: bool, uses: Vec<KdlNode>) -> Vec<KdlNode> {
    if is_root {
        return uses;
    }

    let mut node = KdlNode::new("dir");
    node.push(directory);
    for child in uses {
        push_child(&mut node, child);
    }

    vec![node]
}
