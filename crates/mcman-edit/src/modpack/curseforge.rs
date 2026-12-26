use std::path::PathBuf;

use mcman_kdl::KdlNamedNode;
use mcman_model::addons::{curseforge::CurseForgeAddon, Addon, AddonKind, AddonSource};
use mcman_modpack::curseforge::{
    CurseForgeManifest, CurseForgeManifestFile, MANIFEST_NAME, MANIFEST_TYPE, MANIFEST_VERSION,
};
use mcman_types::Side;
use serde_json::{json, Value};

use crate::{
    directories::in_directories,
    files::{FilesByPath, PackFiles},
    modpack::{
        file_entry, file_name, folder_at, inside_the_pack, joined, json, pack_entry_of,
        set_pack_field, PackField,
    },
    Actions, Edit, EditError, Entry, EntryId, EntryKind, EntrySource, FileChange, FileContents,
    Listing, NewAddon, PackDocument, PackHeader, Place, Release,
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
        if manifest.manifest_type != MANIFEST_TYPE || manifest.manifest_version != MANIFEST_VERSION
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
        let written = self.manifest().map(|manifest| manifest.overrides);

        written.unwrap_or_default().trim_end_matches('/').to_owned()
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

    fn add(&mut self, place: &Place, addon: &NewAddon) -> Result<EntryId, EditError> {
        let download = addon.download.as_ref().ok_or(EditError::Unsupported)?;

        if let Listing::CurseForge { project, file } = download.listing {
            if self.is_listed(project) {
                return Err(EditError::AlreadyExists(addon.title.clone()));
            }
            self.change_listed(|files| {
                files.push(json!({ "projectID": project, "fileID": file, "required": true }));

                Ok(())
            })?;

            return Ok(listed_id(project));
        }

        let folder = match place {
            Place::End => addon.folder.to_owned(),
            place => folder_at(&self.entries(), place)?,
        };
        let inside = joined(&folder, file_name(&download.file_name)?);
        let path = joined(&self.overrides(), &inside);
        inside_the_pack(&path)?;
        if self.files.current.contains_key(&path) {
            return Err(EditError::AlreadyExists(inside));
        }
        self.files.current.insert(
            path.clone(),
            FileContents::Download {
                url: download.url.clone(),
                checksums: download.checksums.clone(),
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

        match is_override && self.files.current.remove(&id.0).is_some() {
            true => Ok(()),
            false => Err(EditError::Unsupported),
        }
    }

    fn set_version(&mut self, id: &EntryId, release: &Release) -> Result<(), EditError> {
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
    let Some(inside) = inside else {
        return file_entry(name, name, None);
    };
    let mut entry = file_entry(name, inside, None);
    entry.actions.remove = true;

    entry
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
    let mut entry = Entry::new(listed_id(file.project_id), EntryKind::Addon, &project);
    entry.node = Addon::NODE_NAME;
    entry.source = Some(EntrySource::Addon(AddonKind::CurseForge));
    entry.addon = Some(AddonSource::CurseForge(CurseForgeAddon {
        project: project.clone(),
        version: Some(version.clone()),
    }));
    entry.version = Some(version.clone());
    entry.version_field = Some("version");
    entry.details = vec![("curseforge", project), ("file id", version)];
    if !file.required {
        entry.details.push(("required", "no".to_owned()));
    }
    entry.actions = Actions {
        remove: true,
        update: true,
        ..Actions::NONE
    };

    entry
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

    fn pack_entry(&self) -> Entry {
        let manifest = json::parsed(&self.files.current, MANIFEST_NAME).unwrap_or_default();

        pack_entry_of(&self.header(), &manifest, &FIELDS)
    }

    fn holds_only_downloads(&self) -> bool {
        true
    }

    fn side_choices(&self) -> &'static [Option<Side>] {
        &[]
    }

    fn apply(&mut self, edit: &Edit) -> Result<Option<EntryId>, EditError> {
        Ok(match edit {
            Edit::Add { place, addon } => Some(self.add(place, addon)?),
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

    fn changes(&self) -> Vec<FileChange> {
        self.files.changes(&[MANIFEST_NAME])
    }

    fn replay(&mut self, changes: &[FileChange]) -> Result<(), EditError> {
        self.files.current = self.files.replayed(changes, &[])?;

        Ok(())
    }

    fn projects_present(&self, _place: &Place, side: Side) -> Vec<String> {
        Entry::modrinth_projects(&self.entries(), side)
    }

    fn duplicate(&self) -> Box<dyn PackDocument> {
        Box::new(self.clone())
    }
}
