use futures::{stream, StreamExt, TryStreamExt};
use mcman_io::{location::Location, relative_path::RelativePath};
use mcman_model::{
    manifest::PackwizInclude,
    package::{
        folder::{PinnedFile, PinnedFolder},
        source::{download::Download, PinnedInput},
        ResolvedPackage,
    },
};
use mcman_modpack::packwiz::{
    PackwizEntry, PackwizError, PackwizListedMetafile, PackwizMetafile, PackwizPackReader,
};
use mcman_output::{Outcome, TaskHandle};
use mcman_types::Side;

use crate::{
    context::{AppContext, CONCURRENCY},
    resolve::{
        include::{
            curseforge::{downloads_from_curseforge, CurseForgeEntry},
            fetch_pack, folder_of, IncludedDownload,
        },
        ProviderError, Resolved,
    },
};

pub async fn resolve(
    ctx: &AppContext,
    manifest: &Location,
    include: &PackwizInclude,
    side: Side,
    parent: &TaskHandle,
) -> Result<Resolved<PackwizInclude>, ProviderError> {
    let fetched = fetch_pack(ctx, manifest, &include.location, include.checksums.as_ref()).await?;
    let reader = PackwizPackReader::parse(fetched.location, &fetched.bytes)?;
    let index = reader.fetch_index(&ctx.cached_http).await?;

    let files: Vec<Option<IncludedFile>> = stream::iter(index.entries())
        .map(|entry| resolve_entry(ctx, entry, side, parent))
        .buffered(CONCURRENCY)
        .try_collect()
        .await?;

    let mut packages: Vec<ResolvedPackage> = Vec::new();
    let mut beside_pack = PinnedFolder {
        location: folder_of(&include.location.to_string()),
        files: Vec::new(),
    };

    let mut on_curseforge = Vec::new();

    for file in files.into_iter().flatten() {
        match file {
            IncludedFile::Download(download) => packages.push(download.into()),
            IncludedFile::OnCurseForge(entry) => on_curseforge.push(entry),
            IncludedFile::BesidePack(file) => beside_pack.files.push(file),
        }
    }

    let from_curseforge = downloads_from_curseforge(ctx, on_curseforge).await?;
    packages.extend(from_curseforge.into_iter().map(ResolvedPackage::from));

    if !beside_pack.files.is_empty() {
        packages.push(ResolvedPackage::of_inputs(vec![PinnedInput::Folder(
            beside_pack,
        )]));
    }

    Ok(Resolved {
        resolved: include.clone(),
        packages,
    })
}

enum IncludedFile {
    Download(IncludedDownload),
    OnCurseForge(CurseForgeEntry),
    BesidePack(PinnedFile),
}

async fn resolve_entry(
    ctx: &AppContext,
    entry: PackwizEntry<'_>,
    side: Side,
    parent: &TaskHandle,
) -> Result<Option<IncludedFile>, ProviderError> {
    let path = entry.path();

    if !entry.is_metafile() {
        return Ok(Some(IncludedFile::BesidePack(PinnedFile {
            path_in_folder: entry.path_from_pack().as_path().to_owned(),
            destination: path.clone(),
            checksums: entry.checksums()?,
            executable: false,
            url: None,
        })));
    }

    let task = parent.task(path.to_string());
    let metafile = entry.read_metafile(&ctx.cached_http).await?;
    task.finish(Outcome::Fetched, None);

    let included = match metafile {
        PackwizListedMetafile::ByUrl(metafile) if metafile.side.overlaps(side) => {
            IncludedFile::Download(IncludedDownload {
                download: to_download(&metafile, path)?,
                side: metafile.side,
            })
        }
        PackwizListedMetafile::OnCurseForge(metafile) if metafile.side.overlaps(side) => {
            IncludedFile::OnCurseForge(CurseForgeEntry {
                metafile_path: path.clone(),
                metafile,
            })
        }
        _ => return Ok(None),
    };

    Ok(Some(included))
}

fn to_download(metafile: &PackwizMetafile, path: &RelativePath) -> Result<Download, PackwizError> {
    Ok(Download {
        url: metafile.download.url.clone(),
        path: metafile.file_path(path),
        checksums: metafile
            .checksums()
            .map_err(PackwizError::invalid_checksums(path))?,
        size: None,
        modrinth: None,
        curseforge: None,
    })
}
