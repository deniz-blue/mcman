use std::{collections::HashMap, path::PathBuf};

use mcman_io::checksum::ChecksumAlgorithm;
use mcman_model::addons::{modrinth::ModrinthAddon, AddonKind, AddonSource};
use mcman_modpack::mrpack::{
    override_path, MrpackEnv, MrpackFile, MrpackGame, MrpackIndex, MrpackSupport, FORMAT_VERSION,
    INDEX_CHECKSUMS, INDEX_NAME,
};
use mcman_types::Side;
use serde_json::{json, Map, Value};

use crate::{
    addon_name,
    directories::in_directories,
    files::{FilesByPath, PackFiles},
    modpack::{
        check_project_is_new, file_entry, file_name, folder_at, in_pack, inside_the_pack,
        is_listed_at, is_override, joined, json, pack_fields, release_file, set_pack_field,
        PackField,
    },
    Actions, Addition, AddonItem, Edit, EditError, Entry, EntryField, EntryId, FileRewrite,
    InsertionPoint, Item, Listing, PackDocument, PackHeader, ProjectVersion,
};

const FIELDS: [PackField; 3] = [
    PackField {
        label: "name",
        key: "name",
        required: true,
    },
    PackField {
        label: "version",
        key: "versionId",
        required: true,
    },
    PackField {
        label: "summary",
        key: "summary",
        required: false,
    },
];

#[derive(Clone)]
pub struct MrpackDocument {
    files: PackFiles,
    identified: HashMap<String, ModrinthAddon>,
}

impl MrpackDocument {
    pub fn new(root: PathBuf, files: FilesByPath) -> Result<Self, EditError> {
        let index: MrpackIndex = json::parsed(&files, INDEX_NAME)?;
        if index.format_version != FORMAT_VERSION || index.game != MrpackGame::Minecraft {
            return Err(EditError::Invalid(format!(
                "only format {FORMAT_VERSION} Minecraft mrpacks can be edited"
            )));
        }

        Ok(Self {
            files: PackFiles::new(root, files),
            identified: HashMap::new(),
        })
    }

    fn listed(&self) -> Vec<MrpackFile> {
        json::parsed::<MrpackIndex>(&self.files.current, INDEX_NAME)
            .map(|index| index.files)
            .unwrap_or_default()
    }

    fn listed_file(&self, id: &EntryId) -> Option<MrpackFile> {
        self.listed()
            .into_iter()
            .find(|file| file.path.to_string() == id.0)
    }

    fn check_free(&self, path: &str) -> Result<(), EditError> {
        inside_the_pack(path)?;
        let is_override = self
            .files
            .current
            .keys()
            .any(|name| override_path(name).is_some_and(|(_, inside)| inside == path));

        if is_override || self.listed_file(&EntryId(path.to_owned())).is_some() {
            Err(EditError::AlreadyExists(path.to_owned()))
        } else {
            Ok(())
        }
    }

    fn change_file(
        &mut self,
        id: &EntryId,
        change: impl FnOnce(&mut Map<String, Value>) -> Result<(), EditError>,
    ) -> Result<(), EditError> {
        json::change(&mut self.files.current, INDEX_NAME, |index| {
            let file = json::array(index, "files")?
                .iter_mut()
                .find(|file| is_listed_at(file, &id.0))
                .ok_or(EditError::Unsupported)?;

            change(json::object(file, "files")?)
        })
    }

    fn add(&mut self, place: &InsertionPoint, addition: &Addition) -> Result<EntryId, EditError> {
        let addon = &addition.addon;
        let file = addition.file.as_ref().ok_or(EditError::Unsupported)?;
        let download = file.download().ok_or(EditError::Unsupported)?;
        check_project_is_new(&self.entries(), addon, file)?;
        let identified = &file.addon;
        let written = download.path.to_string();
        let name = file_name(&written)?;
        let folder = folder_at(&self.entries(), place)?;
        let path = joined(&folder, name);
        self.check_free(&path)?;
        let hashes = hashes(
            download.checksum(ChecksumAlgorithm::Sha1),
            download.checksum(ChecksumAlgorithm::Sha512),
            &addon_name(addon),
        )?;
        let size = download.size.ok_or_else(|| no_size(&addon_name(addon)))?;
        let states_env = self.listed().iter().any(|file| file.env.is_some());
        let env = addon
            .meta
            .side
            .and_then(MrpackEnv::limited_to)
            .or(states_env.then(|| env_for(Side::Both, None)));

        let mut file = Map::new();
        file.insert("path".to_owned(), path.clone().into());
        file.insert("hashes".to_owned(), hashes);
        if let Some(env) = env {
            file.insert("env".to_owned(), json!(env));
        }
        file.insert("downloads".to_owned(), json!([download.url]));
        file.insert("fileSize".to_owned(), size.into());
        json::change(&mut self.files.current, INDEX_NAME, |index| {
            json::array(index, "files")?.push(Value::Object(file));

            Ok(())
        })?;
        if let Some(AddonSource::Modrinth(listed)) = identified {
            if let Some(version) = &listed.version {
                let sha512 = download.checksum(ChecksumAlgorithm::Sha512);
                self.identify(sha512, &listed.id, version);
            }
        }

        Ok(EntryId(path))
    }

    fn remove(&mut self, id: &EntryId) -> Result<(), EditError> {
        if self.listed_file(id).is_none() {
            return match override_path(&id.0).and_then(|_| self.files.current.remove(&id.0)) {
                Some(_) => Ok(()),
                None => Err(EditError::Unsupported),
            };
        }

        json::change(&mut self.files.current, INDEX_NAME, |index| {
            json::array(index, "files")?.retain(|file| !is_listed_at(file, &id.0));

            Ok(())
        })
    }

    fn relocate(&mut self, id: &EntryId, place: &InsertionPoint) -> Result<EntryId, EditError> {
        let file = self.listed_file(id).ok_or(EditError::Unsupported)?;
        let folder = folder_at(&self.entries(), place)?;
        let path = joined(&folder, file.path.file_name().unwrap_or_default());
        if path == id.0 {
            return Ok(id.clone());
        }
        self.check_free(&path)?;
        self.change_file(id, |file| {
            file.insert("path".to_owned(), path.clone().into());

            Ok(())
        })?;

        Ok(EntryId(path))
    }

    fn set_side(&mut self, id: &EntryId, side: Side) -> Result<(), EditError> {
        let file = self.listed_file(id).ok_or(EditError::Unsupported)?;
        if file.env.is_none() && side == Side::Both {
            return Ok(());
        }
        let env = env_for(side, file.env);

        self.change_file(id, |file| {
            match file.get_mut("env").and_then(Value::as_object_mut) {
                Some(written) => {
                    written.insert("client".to_owned(), json!(env.client));
                    written.insert("server".to_owned(), json!(env.server));
                }
                None => {
                    file.insert("env".to_owned(), json!(env));
                }
            }

            Ok(())
        })
    }

    fn set_version(
        &mut self,
        id: &EntryId,
        release: &ProjectVersion,
    ) -> Result<EntryId, EditError> {
        let file = self.listed_file(id).ok_or(EditError::Unsupported)?;
        let folder = file.path.parent().map(|folder| folder.to_string());
        let (download, name) = release_file(release)?;
        let path = joined(folder.as_deref().unwrap_or_default(), &name);
        if path != id.0 {
            self.check_free(&path)?;
        }
        let sha512 = download.checksum(ChecksumAlgorithm::Sha512);
        let hashes = hashes(
            download.checksum(ChecksumAlgorithm::Sha1),
            sha512,
            &release.number,
        )?;
        let size = download.size.ok_or_else(|| no_size(&release.number))?;
        let url = download.url.as_deref().unwrap_or_default();

        self.change_file(id, |file| {
            if path != id.0 {
                file.insert("path".to_owned(), path.clone().into());
            }
            file.insert("hashes".to_owned(), hashes);
            file.insert("downloads".to_owned(), json!([url]));
            file.insert("fileSize".to_owned(), size.into());

            Ok(())
        })?;
        let held = file.hashes.get(ChecksumAlgorithm::Sha512);
        let project = held.and_then(|hash| self.identified.get(hash));
        if let Some(project) = project.map(|found| found.id.clone()) {
            self.identify(sha512, &project, &release.id);
        }

        Ok(EntryId(path))
    }

    fn identify(&mut self, sha512: Option<&str>, project: &str, version: &str) {
        if let Some(sha512) = sha512 {
            let found = ModrinthAddon::new(project, Some(version.to_owned()));
            self.identified.insert(sha512.to_owned(), found);
        }
    }

    fn download_entry(&self, file: &MrpackFile) -> Entry {
        let sha512 = file.hashes.get(ChecksumAlgorithm::Sha512);

        download_entry(file, sha512.and_then(|hash| self.identified.get(hash)))
    }
}

fn hashes(sha1: Option<&str>, sha512: Option<&str>, of: &str) -> Result<Value, EditError> {
    match (sha1, sha512) {
        (Some(sha1), Some(sha512)) => Ok(json!({ "sha1": sha1, "sha512": sha512 })),
        _ => Err(EditError::Invalid(format!(
            "an mrpack needs a sha1 and a sha512 for {of}"
        ))),
    }
}

fn no_size(of: &str) -> EditError {
    EditError::Invalid(format!("an mrpack needs the file size of {of}"))
}

fn env_for(side: Side, held: Option<MrpackEnv>) -> MrpackEnv {
    let support = |wanted: bool, held: Option<MrpackSupport>| match (wanted, held) {
        (false, _) => MrpackSupport::Unsupported,
        (true, Some(MrpackSupport::Optional)) => MrpackSupport::Optional,
        (true, _) => MrpackSupport::Required,
    };

    MrpackEnv {
        client: support(side != Side::Server, held.map(|env| env.client)),
        server: support(side != Side::Client, held.map(|env| env.server)),
    }
}

fn download_entry(file: &MrpackFile, found: Option<&ModrinthAddon>) -> Entry {
    let path = file.path.to_string();
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", &path));
    let listing = match found {
        Some(addon) => Listing::Addon(AddonSource::Modrinth(addon.clone())),
        None => Listing::Unnamed(AddonKind::Download),
    };
    let item = Item::Addon(AddonItem {
        sha512: file
            .hashes
            .get(ChecksumAlgorithm::Sha512)
            .map(str::to_owned),
        ..AddonItem::of(listing)
    });

    let mut entry = Entry::new(EntryId(path.clone()), name, item);
    entry.folder = folder.to_owned();
    entry.meta.side = file.env.map(|_| file.side());

    entry
}

fn download_details(file: &MrpackFile) -> Vec<(&'static str, String)> {
    let env = file.env.map(|env| {
        let word = |support| match support {
            MrpackSupport::Required => "required",
            MrpackSupport::Optional => "optional",
            MrpackSupport::Unsupported => "unsupported",
            MrpackSupport::Unknown => "unknown",
        };

        format!("client {}, server {}", word(env.client), word(env.server))
    });
    let (algorithm, hash) = file.hashes.strongest();
    let details = [
        ("file", Some(file.path.to_string())),
        ("url", Some(file.url().unwrap_or_default().to_owned())),
        ("hash", Some(format!("{} {hash}", algorithm.name()))),
        ("size", Some(format!("{} bytes", file.file_size))),
        ("env", env),
    ];

    details
        .into_iter()
        .filter_map(|(label, value)| Some((label, value?)))
        .collect()
}

fn entry_of_file(name: &str) -> Entry {
    let Some((side, inside)) = override_path(name) else {
        return file_entry(name, name, None);
    };

    file_entry(name, inside, Some(side).filter(|side| *side != Side::Both))
}

impl PackDocument for MrpackDocument {
    fn header(&self) -> PackHeader {
        match json::parsed::<MrpackIndex>(&self.files.current, INDEX_NAME) {
            Ok(index) => PackHeader::of_versions(index.name, &index.dependencies),
            Err(_) => PackHeader::default(),
        }
    }

    fn entries(&self) -> Vec<Entry> {
        let downloads = self.listed();
        let files = self.files.current.keys().filter(|name| *name != INDEX_NAME);

        in_directories(
            downloads
                .iter()
                .map(|file| self.download_entry(file))
                .chain(files.map(|name| entry_of_file(name)))
                .collect(),
        )
    }

    fn fields(&self, id: &EntryId) -> Vec<EntryField> {
        pack_fields(id, &self.files.current, INDEX_NAME, &FIELDS)
    }

    fn details(&self, id: &EntryId) -> Vec<(&'static str, String)> {
        if *id == EntryId::of_the_pack() {
            return self.header().version_details();
        }

        match self.listed_file(id) {
            Some(file) => download_details(&file),
            None => in_pack(&self.files.current, id, override_path(&id.0).is_some()),
        }
    }

    fn actions(&self, entry: &Entry) -> Actions {
        let Item::Addon(addon) = &entry.item else {
            let remove = is_override(entry);

            return Actions {
                remove,
                ..Actions::default()
            };
        };
        let is_known = addon.listing.addon().is_some();

        Actions {
            remove: true,
            relocate: true,
            set_side: true,
            update: is_known,
            pin: false,
            version_field: is_known.then_some("version"),
        }
    }

    fn side_choices(&self) -> &'static [Option<Side>] {
        &[Some(Side::Client), Some(Side::Server), Some(Side::Both)]
    }

    fn listed_checksums(&self) -> &'static [ChecksumAlgorithm] {
        &INDEX_CHECKSUMS
    }

    fn hashes_to_identify(&self) -> Vec<String> {
        self.listed()
            .iter()
            .filter_map(|file| file.hashes.get(ChecksumAlgorithm::Sha512))
            .filter(|hash| !self.identified.contains_key(*hash))
            .map(str::to_owned)
            .collect()
    }

    fn identify_files(&mut self, by_sha512: &HashMap<String, ModrinthAddon>) {
        for hash in self.hashes_to_identify() {
            if let Some(found) = by_sha512.get(&hash) {
                self.identified.insert(hash, found.clone());
            }
        }
    }

    fn apply(&mut self, edit: &Edit) -> Result<Option<EntryId>, EditError> {
        Ok(match edit {
            Edit::Add { place, addition } => Some(self.add(place, addition)?),
            Edit::Remove { id } => {
                self.remove(id)?;
                None
            }
            Edit::Move { id, place } => Some(self.relocate(id, place)?),
            Edit::SetSide { id, side } => {
                self.set_side(id, side.ok_or(EditError::Unsupported)?)?;
                Some(id.clone())
            }
            Edit::SetVersion { id, release } => Some(self.set_version(id, release)?),
            Edit::SetField { id, name, value } if *id == EntryId::of_the_pack() => {
                set_pack_field(
                    &mut self.files.current,
                    INDEX_NAME,
                    &FIELDS,
                    name,
                    value.as_ref(),
                )?;
                Some(id.clone())
            }
            Edit::AddNode { .. }
            | Edit::SetField { .. }
            | Edit::ClearVersion { .. }
            | Edit::Pin { .. } => return Err(EditError::Unsupported),
        })
    }

    fn changes(&self) -> Vec<FileRewrite> {
        self.files.changes(&[INDEX_NAME])
    }

    fn replay(&mut self, changes: &[FileRewrite]) -> Result<(), EditError> {
        self.files.current = self.files.replayed(changes, &[])?;

        Ok(())
    }
}
