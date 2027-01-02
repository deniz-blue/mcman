use crate::{
    entry_name,
    files::FilesByPath,
    modpack::joined,
    packwiz::{index, metafile, PackwizFolderPack, METAFILE_SUFFIX},
    Edit, EditError, EntryId, FileContents, InsertionPoint, NewAddon,
};
use mcman_model::addons::AddonSource;

pub fn apply(pack: &mut PackwizFolderPack, edit: &Edit) -> Result<Option<EntryId>, EditError> {
    let mut files = pack.files.current.clone();
    let id = match edit {
        Edit::Add { place, addon } => Some(add(pack, &mut files, place, addon)?),
        Edit::Remove { id } => {
            take(&mut files, id)?;
            None
        }
        Edit::Move { id, place } => Some(relocate(pack, &mut files, id, place)?),
        Edit::SetSide { id, side } => {
            let side = side.ok_or(EditError::Unsupported)?;
            let text = metafile::with_side(pack_text(pack, id)?, side)?;
            files.insert(id.0.clone(), FileContents::Text(text));
            Some(id.clone())
        }
        Edit::SetVersion { id, release } => {
            let text = metafile::with_release(pack_text(pack, id)?, release)?;
            files.insert(id.0.clone(), FileContents::Text(text));
            Some(id.clone())
        }
        Edit::Pin { id, release } => {
            let held = metafile::with_release(pack_text(pack, id)?, release)?;
            let text = metafile::with_pin(&held)?;
            files.insert(id.0.clone(), FileContents::Text(text));
            Some(id.clone())
        }
        Edit::AddNode { .. } | Edit::SetField { .. } => return Err(EditError::Unsupported),
        Edit::ClearVersion { id } => {
            let text = metafile::without_pin(pack_text(pack, id)?)?;
            files.insert(id.0.clone(), FileContents::Text(text));
            Some(id.clone())
        }
    };

    if files != pack.files.current {
        index::refresh(&mut files, &Default::default())?;
        pack.files.current = files;
    }

    Ok(id)
}

fn pack_text<'a>(pack: &'a PackwizFolderPack, id: &EntryId) -> Result<&'a str, EditError> {
    pack.text(&id.0).ok_or(EditError::Unsupported)
}

fn take(files: &mut FilesByPath, id: &EntryId) -> Result<FileContents, EditError> {
    if !id.0.ends_with(METAFILE_SUFFIX) {
        return Err(EditError::Unsupported);
    }

    files.remove(&id.0).ok_or(EditError::NoSuchEntry)
}

fn folder_of(place: &InsertionPoint) -> &str {
    let parent = |path: &'_ str| path.rfind('/').unwrap_or(0);

    match place {
        InsertionPoint::Into(EntryId(folder)) => folder.trim_end_matches('/'),
        InsertionPoint::Before(EntryId(path)) | InsertionPoint::After(EntryId(path)) => {
            let path = path.trim_end_matches('/');
            &path[..parent(path)]
        }
        InsertionPoint::End => "",
    }
}

fn put(
    pack: &PackwizFolderPack,
    files: &mut FilesByPath,
    place: &InsertionPoint,
    name: &str,
    contents: FileContents,
) -> Result<EntryId, EditError> {
    let path = joined(folder_of(place), name);

    if files.contains_key(&path) {
        return Err(EditError::AlreadyExists(path));
    }
    if pack.ignore.excludes(&path) {
        return Err(EditError::Invalid(format!(
            "`{path}` is ignored by .packwizignore"
        )));
    }
    files.insert(path.clone(), contents);

    Ok(EntryId(path))
}

fn add(
    pack: &PackwizFolderPack,
    files: &mut FilesByPath,
    place: &InsertionPoint,
    addon: &NewAddon,
) -> Result<EntryId, EditError> {
    let separator = match &addon.source {
        AddonSource::GitHub(_) => Some('/'),
        AddonSource::Maven(_) => Some(':'),
        _ => None,
    };
    let name = entry_name(&addon.source);
    let stem = separator
        .and_then(|separator| name.rsplit_once(separator))
        .map_or(name.as_str(), |(_, last)| last);
    let is_file_name = !["", ".", ".."].contains(&stem) && !stem.contains(['/', '\\']);
    if !is_file_name {
        return Err(EditError::Invalid(format!("`{name}` is not a file name")));
    }
    let name = format!("{stem}{METAFILE_SUFFIX}");
    let contents = FileContents::Text(metafile::written(addon)?);

    let place = match place {
        InsertionPoint::End => InsertionPoint::Into(EntryId(addon.folder().to_owned())),
        place => place.clone(),
    };

    put(pack, files, &place, &name, contents)
}

fn relocate(
    pack: &PackwizFolderPack,
    files: &mut FilesByPath,
    id: &EntryId,
    place: &InsertionPoint,
) -> Result<EntryId, EditError> {
    let contents = take(files, id)?;
    let name = id.0.rsplit('/').next().unwrap_or_default();
    let moved = put(pack, files, place, name, contents)?;
    index::rename(files, &id.0, &moved.0)?;

    Ok(moved)
}
