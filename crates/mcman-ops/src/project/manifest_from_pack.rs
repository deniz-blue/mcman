use std::{
    collections::{BTreeMap, HashMap},
    fmt,
};

use mcman_api::{
    curseforge::{CurseForgeClass, CurseForgeMod},
    modrinth::{
        ModrinthClient, ModrinthHashAlgorithm, ModrinthProject, ModrinthProjectId, ModrinthVersion,
        ModrinthVersionId,
    },
};
use mcman_io::{
    checksum::ChecksumAlgorithm,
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
    manifest::{EntryKind, Include, IncludedPack, PackFormat},
    package::{source::download::Download, ResolvedPackage},
    platform::Platform,
};
use mcman_modpack::{packweave::MODPACK_JSON, packwiz::UNSUP_VERSION};
use mcman_output::TaskHandle;
use mcman_types::Side;
use miette::Result;

use crate::{
    context::AppContext,
    editing::ModpackKind,
    export::loaders::platforms_of_loader_versions,
    package_cache::{cache_package, ObjectFile},
    resolve::{
        addon::ResolveContext,
        fetch_projects, fetch_versions,
        include::{read_pack_header, resolve_include, PackHeader},
        FetchedThisRun,
    },
};

pub const LOOSE_FILES_FOLDERS: [&str; 3] = ["files", "client-files", "server-files"];

pub struct ManifestFromPack {
    pub manifest: String,
    pub loose_files: Vec<ObjectFile>,
}

pub(crate) struct ManifestEntry {
    pub directory: RelativePath,
    pub side: Side,
    pub meta: AddonMeta,
    pub source: AddonSource,
}

pub(crate) struct NewManifest {
    pub meta: KdlNode,
    pub platforms: Vec<Platform>,
    pub entries: Vec<ManifestEntry>,
    pub loose_files: Vec<LooseFile>,
    pub target: KdlNode,
}

fn declared_meta(
    source: &AddonSource,
    file: &RelativePath,
    pack: &PackageMeta,
    project_title: Option<&str>,
) -> AddonMeta {
    let display_name_without_a_pack = project_title.or(file.file_stem());
    let name_without_a_pack = match source {
        AddonSource::Modrinth(addon) => Some(addon.id.as_str()),
        _ => file.file_stem(),
    };

    AddonMeta {
        display_name: pack
            .display_name
            .clone()
            .filter(|name| Some(name.as_str()) != display_name_without_a_pack),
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
    let header = read_pack_header(ctx, manifest, include.kind(), pack).await?;
    let platforms = platforms_of_loader_versions(&header.loader_versions)?;
    let this_run = FetchedThisRun::default();
    let root = RelativePath::root();
    let context = ResolveContext {
        app: ctx,
        manifest,
        platforms: &[],
        folder: &root,
        this_run: &this_run,
        parent,
    };
    let resolved = resolve_include(&context, &include, Side::Both).await?;

    let (downloads, loose_files) = sort_packages(ctx, manifest, &resolved.packages, parent).await?;
    let entries = manifest_entries(ctx, &downloads, &platforms).await?;

    let in_project = loose_files
        .iter()
        .map(LooseFile::in_project)
        .collect::<Result<_, _>>()?;
    let manifest = NewManifest {
        meta: meta_node(&header),
        platforms,
        entries,
        loose_files,
        target: NewManifest::target("pack", "./out/pack", include.type_name()),
    };

    Ok(ManifestFromPack {
        manifest: manifest.to_string(),
        loose_files: in_project,
    })
}

async fn sort_packages(
    ctx: &AppContext,
    manifest: &Location,
    packages: &[ResolvedPackage],
    parent: &TaskHandle,
) -> Result<(Vec<(Download, PackageMeta)>, Vec<LooseFile>)> {
    let root = RelativePath::root();
    let mut downloads = Vec::new();
    let mut loose_files = Vec::new();

    for package in packages {
        if let Some(files) = package.plain_downloads() {
            downloads.extend(
                files
                    .into_iter()
                    .map(|download| (download.clone(), package.meta.clone())),
            );
        } else {
            let entry = PackageEntry {
                id: package.id(),
                kind: EntryKind::Include,
                label: loose_files_folder(package.meta.side).to_owned(),
                directory: &root,
                package,
            };
            let files = cache_package(ctx, manifest, &entry, parent, None).await?;
            loose_files.extend(files.into_iter().map(|file| LooseFile {
                side: package.meta.side,
                file,
            }));
        }
    }

    Ok((downloads, loose_files))
}

async fn manifest_entries(
    ctx: &AppContext,
    downloads: &[(Download, PackageMeta)],
    platforms: &[Platform],
) -> Result<Vec<ManifestEntry>> {
    let on_curseforge = CurseForgeFiles::fetch(ctx, downloads).await?;
    let elsewhere: Vec<&Download> = downloads
        .iter()
        .map(|(download, _)| download)
        .filter(|download| on_curseforge.source_of(download).is_none())
        .collect();
    let on_modrinth = ModrinthFiles::fetch(ctx, &elsewhere, platforms).await?;

    Ok(downloads
        .iter()
        .map(|(download, pack)| {
            let source = on_curseforge
                .source_of(download)
                .unwrap_or_else(|| on_modrinth.source_of(download));
            let project_title = match &source {
                AddonSource::CurseForge(_) => on_curseforge.title_of(download),
                AddonSource::Modrinth(_) => on_modrinth.title_of(download),
                _ => None,
            };

            ManifestEntry {
                directory: download.path.parent().unwrap_or_default(),
                side: pack.side,
                meta: declared_meta(&source, &download.path, pack, project_title),
                source,
            }
        })
        .collect())
}

pub(crate) struct LooseFile {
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
    let inside = match pack {
        Location::Path(path) => ModpackKind::of_archive(path),
        Location::Url(_) => None,
    };
    let kind = inside.or_else(|| {
        let name = pack.to_string();
        if name.ends_with(".zip") {
            Some(ModpackKind::CurseForge)
        } else if name.ends_with(".mrpack") {
            Some(ModpackKind::Mrpack)
        } else {
            name.ends_with(MODPACK_JSON)
                .then_some(ModpackKind::Packweave)
        }
    });

    kind.map_or(PackFormat::Packwiz, ModpackKind::format)
        .holding(IncludedPack::at(location))
}

struct CurseForgeFiles {
    projects: HashMap<u64, CurseForgeMod>,
}

impl CurseForgeFiles {
    async fn fetch(ctx: &AppContext, downloads: &[(Download, PackageMeta)]) -> Result<Self> {
        let ids: Vec<u64> = downloads
            .iter()
            .filter_map(|(download, _)| Some(download.curseforge.as_ref()?.project_id))
            .collect();
        let Some(client) = ctx.curseforge().filter(|_| !ids.is_empty()) else {
            return Ok(Self {
                projects: HashMap::new(),
            });
        };
        let projects = client
            .mods(&ids)
            .await?
            .into_iter()
            .map(|project| (project.id, project))
            .collect();

        Ok(Self { projects })
    }

    fn title_of(&self, download: &Download) -> Option<&str> {
        let origin = download.curseforge.as_ref()?;

        Some(&self.projects.get(&origin.project_id)?.name)
    }

    fn source_of(&self, download: &Download) -> Option<AddonSource> {
        let origin = download.curseforge.as_ref()?;
        let project = self.projects.get(&origin.project_id)?;
        let is_mod = project.class_id == Some(CurseForgeClass::Mods);

        Some(AddonSource::CurseForge(CurseForgeAddon {
            project: if is_mod {
                project.slug.clone()
            } else {
                project.id.to_string()
            },
            version: Some(origin.file_id.to_string()),
            channel: None,
        }))
    }
}

struct ModrinthFiles {
    versions_by_url: HashMap<String, ModrinthVersion>,
    projects: HashMap<ModrinthProjectId, ModrinthProject>,
    platform_loaders: Vec<String>,
}

impl ModrinthFiles {
    async fn fetch(
        ctx: &AppContext,
        downloads: &[&Download],
        platforms: &[Platform],
    ) -> Result<Self> {
        let client = ctx.modrinth();
        let mut versions_by_url = recorded_versions(&client, downloads).await?;
        versions_by_url.extend(versions_of_contents(&client, downloads).await?);

        let mut project_ids: Vec<ModrinthProjectId> = versions_by_url
            .values()
            .map(|version| version.project_id.clone())
            .collect();
        project_ids.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        project_ids.dedup();

        let projects = fetch_projects(&client, &project_ids)
            .await?
            .into_iter()
            .map(|project| (project.id.clone(), project))
            .collect();

        Ok(Self {
            versions_by_url,
            projects,
            platform_loaders: Platform::loaders(platforms),
        })
    }

    fn title_of(&self, download: &Download) -> Option<&str> {
        let version = self.versions_by_url.get(&download.url)?;

        Some(&self.projects.get(&version.project_id)?.title)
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
        let version = self.versions_by_url.get(&download.url)?;
        let slug = &self.projects.get(&version.project_id)?.slug;
        let file_name = file_name.to_string();
        let is_primary_file = version.primary_file()?.filename == file_name;
        let can_be_named = version.files.iter().any(|file| file.filename == file_name)
            && !file_name.contains(char::is_whitespace);
        let first_loader = version.loaders.first()?;
        let runs_on_platform = version
            .loaders
            .iter()
            .any(|loader| self.platform_loaders.contains(loader));

        (is_primary_file || can_be_named).then(|| ModrinthAddon {
            id: slug.clone(),
            version: Some(version.id.to_string()),
            channel: None,
            loader: (!runs_on_platform).then(|| first_loader.clone()),
            files: if is_primary_file {
                Vec::new()
            } else {
                vec![file_name]
            },
        })
    }
}

async fn recorded_versions(
    client: &ModrinthClient,
    downloads: &[&Download],
) -> Result<HashMap<String, ModrinthVersion>> {
    let recorded: Vec<(&str, ModrinthVersionId)> = downloads
        .iter()
        .filter_map(|download| {
            let version = download.modrinth.as_ref()?.version_id.clone();

            Some((download.url.as_str(), ModrinthVersionId(version)))
        })
        .collect();
    let ids: Vec<ModrinthVersionId> = recorded.iter().map(|(_, id)| id.clone()).collect();
    let versions = fetch_versions(client, &ids).await?;

    Ok(recorded
        .into_iter()
        .filter_map(|(url, id)| {
            let version = versions.iter().find(|version| version.id == id)?;

            Some((url.to_owned(), version.clone()))
        })
        .collect())
}

async fn versions_of_contents(
    client: &ModrinthClient,
    downloads: &[&Download],
) -> Result<HashMap<String, ModrinthVersion>> {
    let mut unasked: Vec<&Download> = downloads
        .iter()
        .copied()
        .filter(|download| download.modrinth.is_none())
        .collect();
    let mut found = HashMap::new();

    for (checksum, algorithm) in [
        (ChecksumAlgorithm::Sha512, ModrinthHashAlgorithm::Sha512),
        (ChecksumAlgorithm::Sha1, ModrinthHashAlgorithm::Sha1),
    ] {
        let (asked, rest): (Vec<&Download>, Vec<&Download>) = unasked
            .into_iter()
            .partition(|download| download.checksums.get(checksum).is_some());
        unasked = rest;
        if asked.is_empty() {
            continue;
        }

        let hashes: Vec<String> = asked
            .iter()
            .filter_map(|download| Some(download.checksums.get(checksum)?.to_owned()))
            .collect();
        let versions = client.versions_of_files(&hashes, algorithm).await?;
        found.extend(asked.into_iter().filter_map(|download| {
            let version = versions.get(download.checksums.get(checksum)?)?;

            Some((download.url.clone(), version.clone()))
        }));
    }

    Ok(found)
}

fn meta_node(header: &PackHeader) -> KdlNode {
    let mut meta = KdlNode::new("meta");
    meta.push(("name", header.name.as_str()));
    for (key, value) in [
        ("author", &header.author),
        ("version", &header.version),
        ("description", &header.description),
    ] {
        if let Some(value) = value {
            meta.push((key, value.as_str()));
        }
    }
    if let Some(unsup) = header.loader_versions.get(UNSUP_VERSION) {
        meta.push((UNSUP_VERSION, unsup.as_str()));
    }

    meta
}

impl NewManifest {
    pub fn target(name: &str, path: &str, kind: &str) -> KdlNode {
        let mut target = KdlNode::new("target");
        target.push(name);
        target.push(("path", path));
        target.push(("type", kind));

        target
    }

    fn nodes_for(&self, side: Side) -> Vec<KdlNode> {
        let mut nodes = directory_nodes(&self.entries, side);
        nodes.extend(loose_file_nodes(&self.loose_files, side));

        nodes
    }

    fn sided_section(&self, side: Side) -> Vec<KdlNode> {
        let inside = self.nodes_for(side);
        if inside.is_empty() {
            return Vec::new();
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

        vec![directory]
    }
}

impl fmt::Display for NewManifest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let platforms = self
            .platforms
            .iter()
            .map(|platform| platform.to_kdl("platform"))
            .collect();
        let sections = [
            vec![self.meta.clone()],
            platforms,
            self.nodes_for(Side::Both),
            self.sided_section(Side::Client),
            self.sided_section(Side::Server),
            vec![self.target.clone()],
        ];
        let text: Vec<String> = sections
            .into_iter()
            .filter(|section| !section.is_empty())
            .map(|section| ManifestSection(section).to_kdl_str())
            .collect();

        formatter.write_str(&text.join("\n"))
    }
}

struct ManifestSection(Vec<KdlNode>);

impl KdlWrite for ManifestSection {
    fn write(&self, node: &mut KdlNode) {
        for child in &self.0 {
            push_child(node, child.clone());
        }
    }
}

fn directory_nodes(entries: &[ManifestEntry], side: Side) -> Vec<KdlNode> {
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
