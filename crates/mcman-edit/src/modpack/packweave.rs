use std::{collections::BTreeMap, path::PathBuf};

use mcman_io::checksum::ChecksumAlgorithm;
use mcman_kdl::KdlNamedNode;
use mcman_model::addons::{
    curseforge::CurseForgeAddon, modrinth::ModrinthAddon, Addon, AddonKind, AddonSource,
};
use mcman_modpack::packweave::{
    PackweaveContent, PackweaveContentType, PackweaveIndex, PackweaveManifest, PackweaveProvider,
    PackweaveSide, PackweaveSource, CONTENT_FOLDER, INDEX_JSON, MODPACK_JSON, NO_LOADER,
    OVERRIDES_FOLDER,
};
use mcman_types::Side;
use serde_json::{json, Map, Value};

use crate::{
    directories::in_directories,
    files::{FilesByPath, PackFiles},
    modpack::{
        check_project_is_new, file_entry, file_name, folder_at, joined, json, pack_entry_of,
        set_pack_field, PackField,
    },
    Actions, Edit, EditError, Entry, EntryId, EntryKind, EntrySource, FileChange, FileContents,
    Listing, ModrinthRef, NewAddon, PackDocument, PackHeader, Place, Release, Setting,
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
        let name = match content.name.is_empty() {
            true => file_stem.trim_end_matches(".json"),
            false => &content.name,
        };

        let mut entry = Entry::new(EntryId(path.to_owned()), EntryKind::Addon, name);
        entry.folder = manifest
            .folder_in_game(kind)
            .map(|folder| folder.to_string())
            .unwrap_or_default();
        entry.node = Addon::NODE_NAME;
        entry.side = Setting {
            own: Some(content.runs_on()),
            inherited: None,
        };
        entry.is_disabled = content.disabled;
        entry.pinned = written["pinned"].as_bool() == Some(true);
        entry.addon = match (content.preferred, &source.id) {
            (PackweaveProvider::Modrinth, Some(id)) => {
                entry.modrinth = Some(ModrinthRef {
                    project: id.clone(),
                    version_id: source.version_id.clone(),
                    sha512: source.sha512.clone(),
                    loader: None,
                });

                Some(AddonSource::Modrinth(ModrinthAddon {
                    id: id.clone(),
                    version: source.version_id.clone(),
                    loader: None,
                    files: Vec::new(),
                }))
            }
            (PackweaveProvider::Curseforge, Some(id)) => {
                entry.version = source.version_id.clone();

                Some(AddonSource::CurseForge(CurseForgeAddon {
                    project: id.clone(),
                    version: source.version_id.clone(),
                }))
            }
            _ => None,
        };
        let kind = entry
            .addon
            .as_ref()
            .map_or(AddonKind::Download, AddonSource::kind);
        entry.source = Some(EntrySource::Addon(kind));
        entry.version_field = entry.addon.is_some().then_some("version");
        let number = written["sources"]
            .as_object()
            .and_then(|sources| {
                let preferred = json!(content.preferred);

                sources.get(preferred.as_str()?)
            })
            .and_then(|source| source["versionNumber"].as_str());
        entry.details = [
            ("file", Some(source.filename.clone())),
            ("url", Some(source.download_url.clone())),
            (
                "hash",
                source.sha512.as_ref().map(|hash| format!("sha512 {hash}")),
            ),
            ("version", number.map(str::to_owned)),
            ("size", source.file_size.map(|size| format!("{size} bytes"))),
            ("disabled", content.disabled.then(|| "yes".to_owned())),
            ("in pack", Some(path.to_owned())),
        ]
        .into_iter()
        .filter_map(|(label, value)| Some((label, value.filter(|value| !value.is_empty())?)))
        .collect();
        entry.actions = Actions {
            remove: true,
            relocate: false,
            set_side: true,
            update: entry.addon.is_some() && !entry.pinned,
            pin: false,
        };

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
        let side = manifest.override_sides.get(inside).copied().or_else(listed);

        match side? {
            PackweaveSide::Client => Some(Side::Client),
            PackweaveSide::Server => Some(Side::Server),
            PackweaveSide::Auto | PackweaveSide::Both => None,
        }
    }

    fn add(&mut self, place: &Place, addon: &NewAddon) -> Result<EntryId, EditError> {
        let download = addon.download.as_ref().ok_or(EditError::Unsupported)?;
        check_project_is_new(&self.entries(), addon)?;
        let manifest = self.manifest().ok_or(EditError::Unsupported)?;
        let folder = match place {
            Place::End => addon.folder.to_owned(),
            place => folder_at(&self.entries(), place)?,
        };
        let kind = PackweaveContentType::ALL
            .into_iter()
            .find(|kind| match place {
                Place::End => kind.folder_in_game() == addon.folder,
                _ => manifest
                    .folder_in_game(*kind)
                    .is_ok_and(|of| of.to_string() == folder),
            })
            .ok_or_else(|| {
                let folder = match folder.as_str() {
                    "" => "the top folder",
                    folder => folder,
                };

                EditError::Invalid(format!("a packweave pack has no content in {folder}"))
            })?;
        let file = PackweaveSource {
            slug: addon.name.clone(),
            filename: file_name(&download.file_name)?.to_owned(),
            download_url: download.url.clone(),
            sha1: download
                .checksums
                .get(ChecksumAlgorithm::Sha1)
                .map(str::to_owned),
            sha512: download
                .checksums
                .get(ChecksumAlgorithm::Sha512)
                .map(str::to_owned),
            file_size: download.size,
            ..PackweaveSource::default()
        };
        let (provider, source) = match &download.listing {
            Listing::Modrinth { project, version } => (
                PackweaveProvider::Modrinth,
                PackweaveSource {
                    id: Some(project.clone()),
                    version_id: Some(version.clone()),
                    ..file
                },
            ),
            Listing::CurseForge { project, file: id } => (
                PackweaveProvider::Curseforge,
                PackweaveSource {
                    id: Some(project.to_string()),
                    version_id: Some(id.to_string()),
                    ..file
                },
            ),
            Listing::Url => (
                PackweaveProvider::Url,
                PackweaveSource {
                    url: Some(download.url.clone()),
                    slug: String::new(),
                    ..file
                },
            ),
        };
        let content = PackweaveContent::added_by_author(
            addon.title.clone(),
            addon.side.unwrap_or(Side::Both),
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
        if let (Some(number), Listing::Modrinth { .. }) = (&addon.version, &download.listing) {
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
                Some(side) => sides.insert(inside.to_owned(), json!(PackweaveSide::from(side))),
                None => sides.shift_remove(inside),
            };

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

    fn set_version(&mut self, id: &EntryId, release: &Release) -> Result<(), EditError> {
        let content = self.content(&id.0).ok_or(EditError::Unsupported)?;
        let provider = json!(content.preferred);
        let provider = provider.as_str().unwrap_or_default().to_owned();
        let name = file_name(&release.file_name)?.to_owned();
        let text = |value: &str| (!value.is_empty()).then(|| json!(value));
        let values = [
            ("versionId", text(&release.version_id)),
            ("filename", text(&name)),
            ("downloadUrl", text(&release.url)),
            ("sha1", text(&release.sha1)),
            ("sha512", text(&release.sha512)),
            ("fileSize", release.size.map(|size| json!(size))),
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
                source.insert("versionNumber".to_owned(), json!(release.version_number));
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
        let at = |files: &[Value], path: &str| {
            files
                .iter()
                .position(|file| file["path"].as_str() == Some(path))
        };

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
        let loader = Some(manifest.loader).filter(|loader| loader != NO_LOADER);
        if let Some(loader) = loader {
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
                let mut entry = file_entry(path, inside, side);
                entry.actions = Actions {
                    remove: true,
                    set_side: true,
                    ..Actions::NONE
                };

                Some(entry)
            })
            .collect();

        in_directories(files)
    }

    fn pack_entry(&self) -> Entry {
        let manifest = json::parsed(&self.files.current, MODPACK_JSON).unwrap_or_default();

        pack_entry_of(&self.header(), &manifest, &FIELDS)
    }

    fn holds_only_downloads(&self) -> bool {
        true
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
            Edit::Add { place, addon } => Some(self.add(place, addon)?),
            Edit::Remove { id } => {
                self.remove(id)?;
                None
            }
            Edit::SetSide { id, side } => {
                self.set_side(id, side.ok_or(EditError::Unsupported)?)?;
                Some(id.clone())
            }
            Edit::SetVersion { id, release } => {
                self.set_version(id, release)?;
                Some(id.clone())
            }
            Edit::Pin { id, release } => {
                self.set_version(id, release)?;
                self.set_pinned(id, true)?;
                Some(id.clone())
            }
            Edit::ClearVersion { id } => {
                self.set_pinned(id, false)?;
                Some(id.clone())
            }
            Edit::SetField { id, name, value } if *id == EntryId::of_the_pack() => {
                set_pack_field(
                    &mut self.files.current,
                    MODPACK_JSON,
                    &FIELDS,
                    name,
                    value.as_ref(),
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

    fn changes(&self) -> Vec<FileChange> {
        self.files.changes(&[INDEX_JSON, MODPACK_JSON])
    }

    fn replay(&mut self, changes: &[FileChange]) -> Result<(), EditError> {
        let mut files = self.files.replayed(changes, &[INDEX_JSON])?;
        if files != self.files.current {
            refresh_index(&self.files.current, &mut files)?;
        }
        self.files.current = files;

        Ok(())
    }

    fn projects_present(&self, _place: &Place, side: Side) -> Vec<String> {
        Entry::modrinth_projects(&self.entries(), side)
    }

    fn duplicate(&self) -> Box<dyn PackDocument> {
        Box::new(self.clone())
    }
}
