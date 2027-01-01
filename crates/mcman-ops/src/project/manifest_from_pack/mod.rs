use mcman_io::location::Location;
use mcman_model::{
    addons::{download::DownloadAddon, Addon, AddonSource},
    manifest::{Group, Include, IncludedPack, Manifest, PackFormat, Target, TargetMeta},
    platform::Platform,
    target::TargetEntry,
};
use mcman_modpack::packweave::MODPACK_JSON;
use mcman_output::TaskHandle;
use mcman_types::Side;
use miette::Result;

use crate::{
    export::loaders::platforms_of_loader_versions,
    project::{
        loose_files::{directories_using, loose_files_folder, LooseFile},
        placed::{directories_of, PlacedAddon},
    },
};
use mcman_modpack::kind::ModpackKind;
use mcman_resolve::{
    addon::ResolveContext,
    context::AppContext,
    entry_converter::EntryConverter,
    fetched_this_run::FetchedThisRun,
    identified::{AddonDownload, IdentifiedFile, IdentifiedFiles},
    include::{read_pack_details, resolve_include},
    package_cache::{cache_package, object_file::ObjectFile},
};

mod curseforge;
mod meta;
mod modrinth;

use curseforge::curseforge_addon;
use meta::declared_meta;
use modrinth::ModrinthFiles;

struct PackDownload<'a> {
    download: DownloadAddon,
    entry: &'a TargetEntry,
}

pub struct ManifestFromPack {
    pub manifest: String,
    pub loose_files: Vec<ObjectFile>,
}

impl ManifestFromPack {
    pub async fn read(
        ctx: &AppContext,
        manifest: &Location,
        pack: &Location,
        parent: &TaskHandle,
    ) -> Result<Self> {
        let include = include_of(pack);
        let details = read_pack_details(ctx, manifest, include.kind(), pack).await?;
        let platforms = platforms_of_loader_versions(&details.loader_versions)?;
        let this_run = FetchedThisRun::default();
        let context = ResolveContext {
            app: ctx,
            manifest,
            platforms: &[],
            this_run: &this_run,
            parent,
        };
        let locked = resolve_include(&context, &include, None).await?;
        let converter = EntryConverter {
            platforms: &[],
            side: Side::Both,
        };
        let entries = converter.target_entries_of_include(&include, &locked)?;

        let (downloads, loose_files) = sort_entries(ctx, manifest, &entries, parent).await?;
        let mut directories = directories_of(placed_addons(ctx, &downloads, &platforms).await?);
        directories.extend(directories_using(&loose_files)?);
        let target = Target {
            name: "pack".to_owned(),
            path: Some("./out/pack".into()),
            kind: include.kind().into(),
        };
        let written = Manifest {
            root: Group {
                meta: TargetMeta::from(&details),
                platforms: platforms.into_iter().map(Into::into).collect(),
                directories,
                targets: vec![target.into()],
                ..Group::default()
            },
        };

        Ok(Self {
            manifest: written.to_string(),
            loose_files: loose_files
                .iter()
                .map(LooseFile::in_project)
                .collect::<Result<_, _>>()?,
        })
    }
}

async fn sort_entries<'a>(
    ctx: &AppContext,
    manifest: &Location,
    entries: &'a [TargetEntry],
    parent: &TaskHandle,
) -> Result<(Vec<PackDownload<'a>>, Vec<LooseFile>)> {
    let mut downloads = Vec::new();
    let mut loose_files = Vec::new();

    for entry in entries {
        if let Some(files) = entry.downloads_if_only_downloads() {
            downloads.extend(
                files
                    .into_iter()
                    .map(|download| PackDownload { download, entry }),
            );
        } else {
            let side = entry.meta.side();
            let row = TargetEntry {
                label: loose_files_folder(side).to_owned(),
                ..entry.clone()
            };
            let files = cache_package(ctx, manifest, &row, parent, None).await?;
            loose_files.extend(files.into_iter().map(|file| LooseFile { side, file }));
        }
    }

    Ok((downloads, loose_files))
}

async fn placed_addons(
    ctx: &AppContext,
    downloads: &[PackDownload<'_>],
    platforms: &[Platform],
) -> Result<Vec<PlacedAddon>> {
    let listed: Vec<AddonDownload> = downloads
        .iter()
        .filter_map(|listed| {
            let addon = listed.entry.addon_of_output_file(0)?;
            let is_curseforge = matches!(addon, AddonSource::CurseForge(_));

            is_curseforge.then(|| AddonDownload {
                addon,
                download: listed.download.clone(),
            })
        })
        .collect();
    let identified = IdentifiedFiles::find(ctx, &listed).await?;
    let on_curseforge =
        |download: &DownloadAddon| identified.of(download).and_then(curseforge_addon);
    let elsewhere: Vec<&PackDownload> = downloads
        .iter()
        .filter(|listed| on_curseforge(&listed.download).is_none())
        .collect();
    let on_modrinth = ModrinthFiles::fetch(ctx, &elsewhere, platforms).await?;

    Ok(downloads
        .iter()
        .map(|listed| {
            let download = &listed.download;
            let source = on_curseforge(download).unwrap_or_else(|| on_modrinth.source_of(download));
            let project_title = match &source {
                AddonSource::CurseForge(_) => {
                    identified.of(download).and_then(IdentifiedFile::title)
                }
                AddonSource::Modrinth(_) => on_modrinth.title_of(download),
                _ => None,
            };
            let pack = &listed.entry.meta;

            PlacedAddon {
                directory: download.path.parent().unwrap_or_default(),
                addon: Addon {
                    meta: declared_meta(&source, &download.path, pack, project_title),
                    source,
                },
            }
        })
        .collect())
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
