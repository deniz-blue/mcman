use std::{collections::BTreeMap, path::PathBuf};

use mcman_io::checksum::ChecksumAlgorithm;
use mcman_model::addons::{
    curseforge::CurseForgeAddon, download::DownloadAddon, modrinth::ModrinthAddon, AddonKind,
    AddonSource,
};
use mcman_modpack::packweave::{
    PackweaveContent, PackweaveContentType, PackweaveIndex, PackweaveManifest, PackweaveProvider,
    PackweaveSide, PackweaveSource, CONTENT_FOLDER, INDEX_JSON, MODPACK_JSON, OVERRIDES_FOLDER,
};
use mcman_types::Side;
use serde_json::{json, Map, Value};

use crate::{
    addon_name,
    directories::in_directories,
    entry_name,
    files::{FilesByPath, PackFiles},
    modpack::{
        check_project_is_new, file_entry, file_name, folder_at, in_pack, is_listed_at, is_override,
        is_same_path, joined, json, pack_fields, release_file, set_pack_field, PackField,
    },
    Actions, Addition, AddonItem, Edit, EditError, Entry, EntryField, EntryId, FileContents,
    FileRewrite, InsertionPoint, Item, Listing, PackDocument, PackHeader, ProjectVersion,
    VersionChange,
};

const FIELDS: [PackField; 2] = [
    PackField {
        label: "name",
        key: "name",
        required: true,
    },
    PackField {
        label: "version",
        key: "version",
        required: true,
    },
];

fn addon_of(provider: PackweaveProvider, source: &PackweaveSource) -> Option<AddonSource> {
    match (provider, &source.id) {
        (PackweaveProvider::Modrinth, Some(id)) => Some(AddonSource::Modrinth(ModrinthAddon::new(
            id,
            source.version_id.clone(),
        ))),
        (PackweaveProvider::Curseforge, Some(id)) => {
            Some(AddonSource::CurseForge(CurseForgeAddon {
                project: id.clone(),
                version: source.version_id.clone(),
                channel: None,
            }))
        }
        _ => None,
    }
}

fn details_of(
    path: &str,
    content: &PackweaveContent,
    source: &PackweaveSource,
    written: &Value,
) -> Vec<(&'static str, String)> {
    let number = written["sources"]
        .as_object()
        .and_then(|sources| {
            let preferred = json!(content.preferred);

            sources.get(preferred.as_str()?)
        })
        .and_then(|source| source["versionNumber"].as_str());
    let hash = source.sha512.as_ref().map(|hash| format!("sha512 {hash}"));

    [
        ("file", Some(source.filename.clone())),
        ("url", Some(source.download_url.clone())),
        ("hash", hash),
        ("version", number.map(str::to_owned)),
        ("size", source.file_size.map(|size| format!("{size} bytes"))),
        ("disabled", content.disabled.then(|| "yes".to_owned())),
        ("in pack", Some(path.to_owned())),
    ]
    .into_iter()
    .filter_map(|(label, value)| Some((label, value.filter(|value| !value.is_empty())?)))
    .collect()
}

fn content_type_at(
    place: &InsertionPoint,
    manifest: &PackweaveManifest,
    folder: &str,
) -> Result<PackweaveContentType, EditError> {
    PackweaveContentType::ALL
        .into_iter()
        .find(|kind| match place {
            InsertionPoint::InFolder(_) => kind.folder_in_game() == folder,
            _ => manifest
                .folder_in_game(*kind)
                .is_ok_and(|of| of.to_string() == folder),
        })
        .ok_or_else(|| {
            let folder = match folder {
                "" => "the top folder",
                folder => folder,
            };

            EditError::Invalid(format!("a packweave pack has no content in {folder}"))
        })
}

fn source_of_addition(
    name: &str,
    download: &DownloadAddon,
    identified: Option<&AddonSource>,
) -> Result<(PackweaveProvider, PackweaveSource), EditError> {
    let checksum = |algorithm| download.checksum(algorithm).map(str::to_owned);
    let file = PackweaveSource {
        slug: name.to_owned(),
        filename: file_name(&download.path.to_string())?.to_owned(),
        download_url: download.url.clone(),
        sha1: checksum(ChecksumAlgorithm::Sha1),
        sha512: checksum(ChecksumAlgorithm::Sha512),
        file_size: download.size,
        ..PackweaveSource::default()
    };

    Ok(match identified {
        Some(AddonSource::Modrinth(listed)) => (
            PackweaveProvider::Modrinth,
            PackweaveSource {
                id: Some(listed.id.clone()),
                version_id: listed.version.clone(),
                ..file
            },
        ),
        Some(AddonSource::CurseForge(listed)) => (
            PackweaveProvider::Curseforge,
            PackweaveSource {
                id: Some(listed.project.clone()),
                version_id: listed.version.clone(),
                ..file
            },
        ),
        _ => (
            PackweaveProvider::Url,
            PackweaveSource {
                url: Some(download.url.clone()),
                slug: String::new(),
                ..file
            },
        ),
    })
}

#[derive(Clone)]
pub struct PackweaveDocument {
    files: PackFiles,
}

impl PackweaveDocument {
    pub fn new(root: PathBuf, files: FilesByPath) -> Result<Self, EditError> {
        json::parsed::<PackweaveManifest>(&files, MODPACK_JSON)?;
        json::parsed::<PackweaveIndex>(&files, INDEX_JSON)?;
        for path in files.keys() {
            if PackweaveContentType::of_content_file(path).is_some() {
                json::parsed::<PackweaveContent>(&files, path)?;
            }
        }

        Ok(Self {
            files: PackFiles::new(root, files),
        })
    }

    fn manifest(&self) -> Option<PackweaveManifest> {
        json::parsed(&self.files.current, MODPACK_JSON).ok()
    }

    fn content(&self, path: &str) -> Option<PackweaveContent> {
        PackweaveContentType::of_content_file(path)?;

        json::parsed(&self.files.current, path).ok()
    }

    fn entry_of_content(
        &self,
        path: &str,
        kind: PackweaveContentType,
        manifest: &PackweaveManifest,
    ) -> Option<Entry> {
        let content = self.content(path)?;
        let written: Value = json::parsed(&self.files.current, path).ok()?;
        let source = content.preferred_source().cloned().unwrap_or_default();
        let file_stem = path.rsplit('/').next().unwrap_or(path);
        let name = if content.name.is_empty() {
            file_stem.trim_end_matches(".json")
        } else {
            &content.name
        };

        let addon = addon_of(content.preferred, &source);
        let number = match &addon {
            Some(AddonSource::CurseForge(addon)) => addon.version.clone(),
            _ => None,
        };
        let listing = addon.map_or(Listing::Unnamed(AddonKind::Download), Listing::Addon);
        let item = Item::Addon(AddonItem {
            sha512: source.sha512.clone(),
            is_pinned: written["pinned"].as_bool() == Some(true),
            ..AddonItem::of(listing)
        });

        let mut entry = Entry::new(EntryId(path.to_owned()), name, item);
        entry.folder = manifest
            .folder_in_game(kind)
            .map(|folder| folder.to_string())
            .unwrap_or_default();
        entry.meta.side = Some(content.runs_on());
        entry.version = number;
        entry.is_disabled = content.disabled;

        Some(entry)
    }

    fn override_side(&self, inside: &str, manifest: &PackweaveManifest) -> Option<Side> {
        let listed = || {
            let index: PackweaveIndex = json::parsed(&self.files.current, INDEX_JSON).ok()?;
            let path = joined(OVERRIDES_FOLDER, inside);

            index
                .files
                .into_iter()
                .find(|file| file.path.to_string() == path)?
                .side
        };
        let side = key_written_for(manifest.override_sides.keys(), inside)
            .map(|key| manifest.override_sides[key])
            .or_else(listed);

        match side? {
            PackweaveSide::Client => Some(Side::Client),
            PackweaveSide::Server => Some(Side::Server),
            PackweaveSide::Auto | PackweaveSide::Both => None,
        }
    }

    fn add(&mut self, place: &InsertionPoint, addition: &Addition) -> Result<EntryId, EditError> {
        let addon = &addition.addon;
        let file = addition.file.as_ref().ok_or(EditError::Unsupported)?;
        let download = file.download().ok_or(EditError::Unsupported)?;
        check_project_is_new(&self.entries(), addon, file)?;
        let manifest = self.manifest().ok_or(EditError::Unsupported)?;
        let folder = folder_at(&self.entries(), place)?;
        let kind = content_type_at(place, &manifest, &folder)?;
        let identified = file.addon.as_ref();
        let (provider, source) =
            source_of_addition(&entry_name(&addon.source), &download, identified)?;
        let content = PackweaveContent::added_by_author(
            addon_name(addon),
            addon.meta.side.unwrap_or(Side::Both),
            provider,
            source,
        );
        let path = format!(
            "{CONTENT_FOLDER}/{}/{}.json",
            kind.folder_in_pack(),
            content.file_name_in_pack()
        );
        if self.files.current.contains_key(&path) {
            return Err(EditError::AlreadyExists(path));
        }
        let mut written = serde_json::to_value(&content)
            .map_err(|error| EditError::Invalid(error.to_string()))?;
        if let (Some(number), Some(AddonSource::Modrinth(_))) =
            (&addition.version_number, identified)
        {
            written["sources"]["modrinth"]["versionNumber"] = json!(number);
        }
        let text = json::new_document(&written)?;
        self.files
            .current
            .insert(path.clone(), FileContents::Text(text));

        Ok(EntryId(path))
    }

    fn change_content(
        &mut self,
        id: &EntryId,
        change: impl FnOnce(&mut Map<String, Value>) -> Result<(), EditError>,
    ) -> Result<(), EditError> {
        if self.content(&id.0).is_none() {
            return Err(EditError::Unsupported);
        }

        json::change(&mut self.files.current, &id.0, |content| {
            change(json::object(content, &id.0)?)
        })
    }

    fn change_override_side(&mut self, inside: &str, side: Option<Side>) -> Result<(), EditError> {
        json::change(&mut self.files.current, MODPACK_JSON, |manifest| {
            let manifest = json::object(manifest, MODPACK_JSON)?;
            let written = side.filter(|side| *side != Side::Both);
            if written.is_none() && !manifest.contains_key("overrideSides") {
                return Ok(());
            }
            let sides = manifest
                .entry("overrideSides")
                .or_insert_with(|| Value::Object(Map::new()));
            let sides = json::object(sides, "overrideSides")?;
            match written {
                Some(side) => {
                    let key = key_written_for(sides.keys(), inside).cloned();
                    let key = key.unwrap_or_else(|| inside.to_owned());
                    sides.insert(key, json!(PackweaveSide::from(side)));
                }
                None => sides.retain(|key, _| !is_same_path(key, inside)),
            }

            Ok(())
        })
    }

    fn remove(&mut self, id: &EntryId) -> Result<(), EditError> {
        if self.content(&id.0).is_some() {
            self.files.current.remove(&id.0);
            return Ok(());
        }
        let inside = inside_overrides(&id.0).ok_or(EditError::Unsupported)?;
        if self.files.current.remove(&id.0).is_none() {
            return Err(EditError::NoSuchEntry);
        }

        self.change_override_side(inside, None)
    }

    fn set_side(&mut self, id: &EntryId, side: Side) -> Result<(), EditError> {
        if let Some(inside) = inside_overrides(&id.0) {
            if !self.files.current.contains_key(&id.0) {
                return Err(EditError::NoSuchEntry);
            }
            return self.change_override_side(inside, Some(side));
        }
        let content = self.content(&id.0).ok_or(EditError::Unsupported)?;
        if content.runs_on() == side {
            return Ok(());
        }
        let left_to_the_project = PackweaveContent {
            side: PackweaveSide::Auto,
            ..content
        };
        let written = match side {
            Side::Both if left_to_the_project.runs_on() == Side::Both => PackweaveSide::Auto,
            Side::Both => PackweaveSide::Both,
            side => PackweaveSide::from(side),
        };

        self.change_content(id, |content| {
            content.insert("side".to_owned(), json!(written));

            Ok(())
        })
    }

    fn set_version(&mut self, id: &EntryId, release: &ProjectVersion) -> Result<(), EditError> {
        let content = self.content(&id.0).ok_or(EditError::Unsupported)?;
        let provider = json!(content.preferred);
        let provider = provider.as_str().unwrap_or_default().to_owned();
        let (download, name) = release_file(release)?;
        let text = |value: &str| (!value.is_empty()).then(|| json!(value));
        let checksum = |algorithm| download.checksum(algorithm).and_then(text);
        let values = [
            ("versionId", text(&release.id)),
            ("filename", text(&name)),
            ("downloadUrl", text(&download.url)),
            ("sha1", checksum(ChecksumAlgorithm::Sha1)),
            ("sha512", checksum(ChecksumAlgorithm::Sha512)),
            ("fileSize", download.size.map(|size| json!(size))),
        ];

        self.change_content(id, |content| {
            let source = content
                .get_mut("sources")
                .and_then(|sources| sources.get_mut(&provider))
                .and_then(Value::as_object_mut)
                .ok_or(EditError::Unsupported)?;
            for (key, value) in values {
                match value {
                    Some(value) => source.insert(key.to_owned(), value),
                    None => source.shift_remove(key),
                };
            }
            if source.contains_key("versionNumber") {
                source.insert("versionNumber".to_owned(), json!(release.number));
            }

            Ok(())
        })
    }

    fn set_pinned(&mut self, id: &EntryId, pinned: bool) -> Result<(), EditError> {
        self.change_content(id, |content| {
            if pinned || content.contains_key("pinned") {
                content.insert("pinned".to_owned(), json!(pinned));
            }

            Ok(())
        })
    }
}

fn key_written_for<'a>(
    mut keys: impl Iterator<Item = &'a String> + Clone,
    path: &str,
) -> Option<&'a String> {
    keys.clone()
        .find(|key| *key == path)
        .or_else(|| keys.find(|key| is_same_path(key, path)))
}

fn inside_overrides(path: &str) -> Option<&str> {
    path.strip_prefix(OVERRIDES_FOLDER)?.strip_prefix('/')
}

fn override_sides(files: &FilesByPath) -> BTreeMap<String, PackweaveSide> {
    json::parsed::<PackweaveManifest>(files, MODPACK_JSON)
        .map(|manifest| manifest.override_sides)
        .unwrap_or_default()
}

fn refresh_index(before: &FilesByPath, after: &mut FilesByPath) -> Result<(), EditError> {
    let changed: Vec<(String, Option<String>, bool)> = before
        .keys()
        .chain(after.keys().filter(|path| !before.contains_key(*path)))
        .filter(|path| *path != MODPACK_JSON && *path != INDEX_JSON)
        .filter(|path| before.get(*path) != after.get(*path))
        .map(|path| {
            let sha1 = after
                .get(path)
                .and_then(FileContents::text)
                .map(|text| ChecksumAlgorithm::Sha1.digest(text.as_bytes()));

            (path.clone(), sha1, !before.contains_key(path))
        })
        .collect();
    let (old, new) = (override_sides(before), override_sides(after));
    let moved_sides: Vec<(String, Option<PackweaveSide>)> = old
        .keys()
        .chain(new.keys())
        .filter(|path| old.get(*path) != new.get(*path))
        .map(|path| (joined(OVERRIDES_FOLDER, path), new.get(path).copied()))
        .collect();

    json::change(after, INDEX_JSON, |index| {
        let files = json::array(index, "files")?;
        let at =
            |files: &[Value], path: &str| files.iter().position(|file| is_listed_at(file, path));

        for (path, sha1, is_new) in changed {
            match (at(files, &path), sha1) {
                (Some(position), Some(sha1)) => files[position]["sha1"] = json!(sha1),
                (Some(position), None) => {
                    files.remove(position);
                }
                (None, Some(sha1)) if is_new => {
                    let position = files
                        .iter()
                        .position(|file| file["path"].as_str() > Some(path.as_str()))
                        .unwrap_or(files.len());
                    files.insert(position, json!({ "path": path, "sha1": sha1 }));
                }
                (None, _) => {}
            }
        }
        for (path, side) in moved_sides {
            let Some(position) = at(files, &path) else {
                continue;
            };
            let listed = json::object(&mut files[position], INDEX_JSON)?;
            match side {
                Some(side) => listed.insert("side".to_owned(), json!(side)),
                None => listed.shift_remove("side"),
            };
        }

        Ok(())
    })
}

impl PackDocument for PackweaveDocument {
    fn header(&self) -> PackHeader {
        let Some(manifest) = self.manifest() else {
            return PackHeader::default();
        };
        let mut versions = BTreeMap::from([("minecraft".to_owned(), manifest.minecraft)]);
        if let Some(loader) = Option::<String>::from(manifest.loader) {
            versions.insert(loader, manifest.loader_version.unwrap_or_default());
        }

        PackHeader::of_versions(manifest.name, &versions)
    }

    fn entries(&self) -> Vec<Entry> {
        let Some(manifest) = self.manifest() else {
            return Vec::new();
        };
        let files = self
            .files
            .current
            .keys()
            .filter(|path| *path != MODPACK_JSON && *path != INDEX_JSON)
            .filter_map(|path| {
                if let Some(kind) = PackweaveContentType::of_content_file(path) {
                    return self.entry_of_content(path, kind, &manifest);
                }
                let Some(inside) = inside_overrides(path) else {
                    return Some(file_entry(path, path, None));
                };
                let side = self.override_side(inside, &manifest);

                Some(file_entry(path, inside, side))
            })
            .collect();

        in_directories(files)
    }

    fn fields(&self, id: &EntryId) -> Vec<EntryField> {
        pack_fields(id, &self.files.current, MODPACK_JSON, &FIELDS)
    }

    fn details(&self, id: &EntryId) -> Vec<(&'static str, String)> {
        if *id == EntryId::of_the_pack() {
            return self.header().version_details();
        }
        let Some(content) = self.content(&id.0) else {
            return in_pack(&self.files.current, id, inside_overrides(&id.0).is_some());
        };
        let written = json::parsed(&self.files.current, &id.0).unwrap_or_default();
        let source = content.preferred_source().cloned().unwrap_or_default();

        details_of(&id.0, &content, &source, &written)
    }

    fn actions(&self, entry: &Entry) -> Actions {
        let Item::Addon(addon) = &entry.item else {
            let is_listed = is_override(entry);

            return Actions {
                remove: is_listed,
                set_side: is_listed,
                ..Actions::default()
            };
        };
        let is_known = addon.listing.addon().is_some();

        Actions {
            remove: true,
            set_side: true,
            update: is_known && !addon.is_pinned,
            version_field: is_known.then_some("version"),
            ..Actions::default()
        }
    }

    fn side_choices(&self) -> &'static [Option<Side>] {
        &[Some(Side::Client), Some(Side::Server), Some(Side::Both)]
    }

    fn listed_checksums(&self) -> &'static [ChecksumAlgorithm] {
        &[ChecksumAlgorithm::Sha1, ChecksumAlgorithm::Sha512]
    }

    fn apply(&mut self, edit: &Edit) -> Result<Option<EntryId>, EditError> {
        let before = self.files.current.clone();
        let applied = match edit {
            Edit::Add { place, addition } => Some(self.add(place, addition)?),
            Edit::Remove { id } => {
                self.remove(id)?;
                None
            }
            Edit::SetSide { id, side } => {
                self.set_side(id, side.ok_or(EditError::Unsupported)?)?;
                Some(id.clone())
            }
            Edit::ChangeVersion { id, change } => {
                match change {
                    VersionChange::Update(version) => self.set_version(id, version)?,
                    VersionChange::Pin(version) => {
                        self.set_version(id, version)?;
                        self.set_pinned(id, true)?;
                    }
                    VersionChange::Unpin => self.set_pinned(id, false)?,
                }
                Some(id.clone())
            }
            Edit::SetField { id, name, value } if *id == EntryId::of_the_pack() => {
                set_pack_field(
                    &mut self.files.current,
                    MODPACK_JSON,
                    &FIELDS,
                    name,
                    value.as_deref(),
                )?;
                Some(id.clone())
            }
            Edit::AddNode { .. } | Edit::Move { .. } | Edit::SetField { .. } => {
                return Err(EditError::Unsupported)
            }
        };
        if before != self.files.current {
            refresh_index(&before, &mut self.files.current)?;
        }

        Ok(applied)
    }

    fn changes(&self) -> Vec<FileRewrite> {
        self.files.changes(&[INDEX_JSON, MODPACK_JSON])
    }

    fn replay(&mut self, changes: &[FileRewrite]) -> Result<(), EditError> {
        let mut files = self.files.replayed(changes, &[INDEX_JSON])?;
        if files != self.files.current {
            refresh_index(&self.files.current, &mut files)?;
        }
        self.files.current = files;

        Ok(())
    }
}
