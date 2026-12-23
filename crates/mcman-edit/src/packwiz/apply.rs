use crate::{
    packwiz::{index, metafile, PackwizContents, PackwizFolderPack, METAFILE_SUFFIX},
    Edit, EditError, EntryId, NewAddon, Place,
};
use mcman_model::addons::AddonSource;

pub fn apply(pack: &mut PackwizFolderPack, edit: &Edit) -> Result<Option<EntryId>, EditError> {
    let mut files = pack.files.clone();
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
            files.insert(id.0.clone(), PackwizContents::Text(text));
            Some(id.clone())
        }
        Edit::SetVersion { id, release } => {
            let text = metafile::with_release(pack_text(pack, id)?, release)?;
            files.insert(id.0.clone(), PackwizContents::Text(text));
            Some(id.clone())
        }
        Edit::Pin { id, release } => {
            let held = metafile::with_release(pack_text(pack, id)?, release)?;
            let text = metafile::with_pin(&held)?;
            files.insert(id.0.clone(), PackwizContents::Text(text));
            Some(id.clone())
        }
        Edit::AddNode { .. } | Edit::SetField { .. } => return Err(EditError::Unsupported),
        Edit::ClearVersion { id } => {
            let text = metafile::without_pin(pack_text(pack, id)?)?;
            files.insert(id.0.clone(), PackwizContents::Text(text));
            Some(id.clone())
        }
    };

    if files != pack.files {
        index::refresh(&mut files)?;
        pack.files = files;
    }

    Ok(id)
}

fn pack_text<'a>(pack: &'a PackwizFolderPack, id: &EntryId) -> Result<&'a str, EditError> {
    pack.text(&id.0).ok_or(EditError::Unsupported)
}

type Files = std::collections::BTreeMap<String, PackwizContents>;

fn take(files: &mut Files, id: &EntryId) -> Result<PackwizContents, EditError> {
    if !id.0.ends_with(METAFILE_SUFFIX) {
        return Err(EditError::Unsupported);
    }

    files.remove(&id.0).ok_or(EditError::NoSuchEntry)
}

fn folder_of(place: &Place) -> &str {
    let parent = |path: &'_ str| path.rfind('/').unwrap_or(0);

    match place {
        Place::Into(EntryId(folder)) => folder.trim_end_matches('/'),
        Place::Before(EntryId(path)) | Place::After(EntryId(path)) => {
            let path = path.trim_end_matches('/');
            &path[..parent(path)]
        }
        Place::End => "",
    }
}

fn put(
    pack: &PackwizFolderPack,
    files: &mut Files,
    place: &Place,
    name: &str,
    contents: PackwizContents,
) -> Result<EntryId, EditError> {
    let path = match folder_of(place) {
        "" => name.to_owned(),
        folder => format!("{folder}/{name}"),
    };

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
    files: &mut Files,
    place: &Place,
    addon: &NewAddon,
) -> Result<EntryId, EditError> {
    let separator = match &addon.source {
        AddonSource::GitHub(_) => Some('/'),
        AddonSource::Maven(_) => Some(':'),
        _ => None,
    };
    let stem = separator
        .and_then(|separator| addon.name.rsplit_once(separator))
        .map_or(addon.name.as_str(), |(_, last)| last);
    let is_file_name = !["", ".", ".."].contains(&stem) && !stem.contains(['/', '\\']);
    if !is_file_name {
        return Err(EditError::Invalid(format!(
            "`{}` is not a file name",
            addon.name
        )));
    }
    let name = format!("{stem}{METAFILE_SUFFIX}");
    let contents = PackwizContents::Text(metafile::written(addon)?);

    let place = match place {
        Place::End => Place::Into(EntryId(addon.folder.to_owned())),
        place => place.clone(),
    };

    put(pack, files, &place, &name, contents)
}

fn relocate(
    pack: &PackwizFolderPack,
    files: &mut Files,
    id: &EntryId,
    place: &Place,
) -> Result<EntryId, EditError> {
    let contents = take(files, id)?;
    let name = id.0.rsplit('/').next().unwrap_or_default();

    put(pack, files, place, name, contents)
}
