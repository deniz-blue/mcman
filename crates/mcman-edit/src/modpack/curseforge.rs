use std::path::PathBuf;

use mcman_io::relative_path::RelativePath;
use mcman_model::addons::{curseforge::CurseForgeAddon, AddonSource};
use mcman_modpack::curseforge::{
    CurseForgeManifest, CurseForgeManifestFile, CurseForgeManifestType, MANIFEST_NAME,
    MANIFEST_VERSION,
};
use mcman_types::Side;
use serde_json::{json, Value};

use crate::{
    addon_name,
    directories::in_directories,
    files::{FilesByPath, PackFiles},
    modpack::{
        file_entry, file_name, folder_at, in_pack, inside_the_pack, is_override, joined, json,
        pack_fields, set_pack_field, PackField,
    },
    Actions, Addition, AddonItem, Edit, EditError, Entry, EntryField, EntryId, FileContents,
    FileRewrite, InsertionPoint, Item, Listing, PackDocument, PackHeader, ReleaseFile,
};

const FIELDS: [PackField; 3] = [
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
    PackField {
        label: "author",
        key: "author",
        required: false,
    },
];

const LISTED_PREFIX: &str = "project:";

#[derive(Clone)]
pub struct CurseForgeDocument {
    files: PackFiles,
}

impl CurseForgeDocument {
    pub fn new(root: PathBuf, files: FilesByPath) -> Result<Self, EditError> {
        let manifest: CurseForgeManifest = json::parsed(&files, MANIFEST_NAME)?;
        if manifest.manifest_type != CurseForgeManifestType::MinecraftModpack
            || manifest.manifest_version != MANIFEST_VERSION
        {
            return Err(EditError::Invalid(format!(
                "only version {MANIFEST_VERSION} CurseForge modpacks can be edited"
            )));
        }
        inside_the_pack(&manifest.overrides)?;

        Ok(Self {
            files: PackFiles::new(root, files),
        })
    }

    fn manifest(&self) -> Option<CurseForgeManifest> {
        json::parsed(&self.files.current, MANIFEST_NAME).ok()
    }

    fn overrides(&self) -> String {
        self.manifest()
            .and_then(|manifest| RelativePath::parse(&manifest.overrides).ok())
            .filter(|folder| !folder.is_root())
            .map(|folder| folder.to_string())
            .unwrap_or_default()
    }

    fn change_listed(
        &mut self,
        change: impl FnOnce(&mut Vec<Value>) -> Result<(), EditError>,
    ) -> Result<(), EditError> {
        json::change(&mut self.files.current, MANIFEST_NAME, |manifest| {
            change(json::array(manifest, "files")?)
        })
    }

    fn is_listed(&self, project: u64) -> bool {
        self.manifest()
            .is_some_and(|manifest| manifest.files.iter().any(|file| file.project_id == project))
    }

    fn add(&mut self, place: &InsertionPoint, addition: &Addition) -> Result<EntryId, EditError> {
        let addon = &addition.addon;
        let file = addition.file.as_ref().ok_or(EditError::Unsupported)?;
        let download = file.download().ok_or(EditError::Unsupported)?;

        if let Some(AddonSource::CurseForge(listed)) = &file.addon {
            let (Some(project), Some(file)) = (listed.project_number(), listed.file_number())
            else {
                return Err(EditError::Unsupported);
            };
            if self.is_listed(project) {
                return Err(EditError::AlreadyExists(addon_name(addon)));
            }
            self.change_listed(|files| {
                files.push(json!({ "projectID": project, "fileID": file, "required": true }));

                Ok(())
            })?;

            return Ok(listed_id(project));
        }

        let folder = folder_at(&self.entries(), place)?;
        let inside = joined(&folder, file_name(&download.path.to_string())?);
        let path = joined(&self.overrides(), &inside);
        inside_the_pack(&path)?;
        if self.files.current.contains_key(&path) {
            return Err(EditError::AlreadyExists(inside));
        }
        let checksums = download.checksums.clone().ok_or(EditError::Unsupported)?;
        self.files.current.insert(
            path.clone(),
            FileContents::Download {
                url: download.url.clone(),
                checksums,
                stored: None,
            },
        );

        Ok(EntryId(path))
    }

    fn remove(&mut self, id: &EntryId) -> Result<(), EditError> {
        if let Some(project) = listed_project(id) {
            return self.change_listed(|files| {
                files.retain(|file| file["projectID"].as_u64() != Some(project));

                Ok(())
            });
        }
        let is_override = id.0.starts_with(&format!("{}/", self.overrides()));

        if is_override && self.files.current.remove(&id.0).is_some() {
            Ok(())
        } else {
            Err(EditError::Unsupported)
        }
    }

    fn set_version(&mut self, id: &EntryId, release: &ReleaseFile) -> Result<(), EditError> {
        let project = listed_project(id).ok_or(EditError::Unsupported)?;
        let file: u64 = release.version_id.parse().map_err(|_| {
            EditError::Invalid(format!("`{}` is not a CurseForge file", release.version_id))
        })?;

        self.change_listed(|files| {
            let listed = files
                .iter_mut()
                .find(|listed| listed["projectID"].as_u64() == Some(project))
                .ok_or(EditError::NoSuchEntry)?;
            json::object(listed, "files")?.insert("fileID".to_owned(), file.into());

            Ok(())
        })
    }
}

fn override_entry(name: &str, overrides: &str) -> Entry {
    let inside = name
        .strip_prefix(overrides)
        .and_then(|rest| rest.strip_prefix('/'));

    file_entry(name, inside.unwrap_or(name), None)
}

fn listed_id(project: u64) -> EntryId {
    EntryId(format!("{LISTED_PREFIX}{project}"))
}

fn listed_project(id: &EntryId) -> Option<u64> {
    id.0.strip_prefix(LISTED_PREFIX)?.parse().ok()
}

fn listed_entry(file: &CurseForgeManifestFile) -> Entry {
    let project = file.project_id.to_string();
    let version = file.file_id.to_string();
    let addon = AddonSource::CurseForge(CurseForgeAddon {
        project: project.clone(),
        version: Some(version.clone()),
        channel: None,
    });
    let item = Item::Addon(AddonItem::of(Listing::Addon(addon)));
    let mut entry = Entry::new(listed_id(file.project_id), project, item);
    entry.version = Some(version);

    entry
}

fn listed_details(file: &CurseForgeManifestFile) -> Vec<(&'static str, String)> {
    let mut details = vec![
        ("curseforge", file.project_id.to_string()),
        ("file id", file.file_id.to_string()),
    ];
    if !file.required {
        details.push(("required", "no".to_owned()));
    }

    details
}

impl PackDocument for CurseForgeDocument {
    fn header(&self) -> PackHeader {
        match self.manifest() {
            Some(manifest) => {
                let versions = manifest.loader_versions();

                PackHeader::of_versions(manifest.name, &versions)
            }
            None => PackHeader::default(),
        }
    }

    fn entries(&self) -> Vec<Entry> {
        let listed = self.manifest().map(|manifest| manifest.files);
        let listed = listed.unwrap_or_default();
        let overrides = self.overrides();
        let files = self.files.current.keys();

        in_directories(
            listed
                .iter()
                .map(listed_entry)
                .chain(
                    files
                        .filter(|name| *name != MANIFEST_NAME)
                        .map(|name| override_entry(name, &overrides)),
                )
                .collect(),
        )
    }

    fn fields(&self, id: &EntryId) -> Vec<EntryField> {
        pack_fields(id, &self.files.current, MANIFEST_NAME, &FIELDS)
    }

    fn details(&self, id: &EntryId) -> Vec<(&'static str, String)> {
        if *id == EntryId::of_the_pack() {
            return self.header().version_details();
        }
        let listed = listed_project(id).and_then(|project| {
            let files = self.manifest()?.files;

            files.into_iter().find(|file| file.project_id == project)
        });

        if let Some(file) = listed {
            return listed_details(&file);
        }
        let inside = id.0.strip_prefix(&self.overrides());
        let is_an_override = inside.is_some_and(|rest| rest.starts_with('/'));

        in_pack(&self.files.current, id, is_an_override)
    }

    fn actions(&self, entry: &Entry) -> Actions {
        if entry.addon_item().is_none() {
            let remove = is_override(entry);

            return Actions {
                remove,
                ..Actions::default()
            };
        }

        Actions {
            remove: true,
            update: true,
            version_field: Some("version"),
            ..Actions::default()
        }
    }

    fn side_choices(&self) -> &'static [Option<Side>] {
        &[]
    }

    fn apply(&mut self, edit: &Edit) -> Result<Option<EntryId>, EditError> {
        Ok(match edit {
            Edit::Add { place, addition } => Some(self.add(place, addition)?),
            Edit::Remove { id } => {
                self.remove(id)?;
                None
            }
            Edit::SetVersion { id, release } => {
                self.set_version(id, release)?;
                Some(id.clone())
            }
            Edit::SetField { id, name, value } if *id == EntryId::of_the_pack() => {
                set_pack_field(
                    &mut self.files.current,
                    MANIFEST_NAME,
                    &FIELDS,
                    name,
                    value.as_ref(),
                )?;
                Some(id.clone())
            }
            Edit::AddNode { .. }
            | Edit::Move { .. }
            | Edit::SetSide { .. }
            | Edit::SetField { .. }
            | Edit::ClearVersion { .. }
            | Edit::Pin { .. } => return Err(EditError::Unsupported),
        })
    }

    fn changes(&self) -> Vec<FileRewrite> {
        self.files.changes(&[MANIFEST_NAME])
    }

    fn replay(&mut self, changes: &[FileRewrite]) -> Result<(), EditError> {
        self.files.current = self.files.replayed(changes, &[])?;

        Ok(())
    }
}
