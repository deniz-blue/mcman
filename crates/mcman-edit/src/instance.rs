use std::{
    collections::{BTreeMap, HashMap},
    path::PathBuf,
};

use mcman_io::{checksum::ChecksumAlgorithm, location::Location};
use mcman_kdl::KdlNamedNode;
use mcman_model::addons::{
    curseforge::CurseForgeAddon, modrinth::ModrinthAddon, Addon, AddonKind, AddonSource,
};
use mcman_modpack::packwiz::PackwizListedMetafile;
use mcman_types::Side;

use crate::{
    directories::in_directories,
    files::PackFiles,
    modpack::{check_project_is_new, file_name, folder_at, joined},
    packwiz::metafile,
    Actions, Edit, EditError, Entry, EntryId, EntryKind, EntrySource, FileChange, FileContents,
    ModrinthFile, ModrinthRef, NewAddon, PackDocument, PackHeader, Place, Release,
};

pub const CONTENT_FOLDERS: [&str; 3] = ["mods", "resourcepacks", "shaderpacks"];
pub const INDEX_FOLDER: &str = ".index";
pub const DISABLED_SUFFIX: &str = ".disabled";
const METAFILE_SUFFIX: &str = ".pw.toml";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstalledJar {
    pub sha512: String,
    pub name: Option<String>,
    pub version: Option<String>,
}

#[derive(Clone)]
pub struct InstanceDocument {
    header: PackHeader,
    game_folder: String,
    files: PackFiles,
    installed: BTreeMap<String, InstalledJar>,
    identified: HashMap<String, ModrinthFile>,
    warning: Option<&'static str>,
}

struct Content<'a> {
    folder: &'a str,
    file_name: &'a str,
}

impl<'a> Content<'a> {
    fn name_when_enabled(&self) -> &'a str {
        self.file_name
            .strip_suffix(DISABLED_SUFFIX)
            .unwrap_or(self.file_name)
    }
}

#[derive(Clone)]
struct Indexed {
    path: String,
    metafile: PackwizListedMetafile,
}

impl InstanceDocument {
    pub fn new(
        root: PathBuf,
        header: PackHeader,
        game_folder: String,
        files: BTreeMap<String, FileContents>,
        installed: BTreeMap<String, InstalledJar>,
        warning: Option<&'static str>,
    ) -> Self {
        Self {
            header,
            game_folder,
            files: PackFiles::new(root, files),
            installed,
            identified: HashMap::new(),
            warning,
        }
    }

    fn content_of<'a>(&self, path: &'a str) -> Option<Content<'a>> {
        let inside = path.strip_prefix(&self.game_folder)?.strip_prefix('/')?;
        let (folder, file_name) = inside.split_once('/')?;
        let is_content = CONTENT_FOLDERS.contains(&folder) && !file_name.contains('/');

        is_content.then_some(Content { folder, file_name })
    }

    fn index_folder(&self, folder: &str) -> String {
        format!("{}/{folder}/{INDEX_FOLDER}", self.game_folder)
    }

    fn indexed(&self) -> HashMap<(String, String), Indexed> {
        let mut found = HashMap::new();
        for folder in CONTENT_FOLDERS {
            let index = format!("{}/", self.index_folder(folder));
            let metafiles = self
                .files
                .current
                .range(index.clone()..)
                .take_while(|(path, _)| path.starts_with(&index));
            for (path, contents) in metafiles {
                let location = Location::Path(PathBuf::from(path));
                let parsed = contents
                    .text()
                    .and_then(|text| PackwizListedMetafile::parse(&location, text.as_bytes()).ok());
                if let Some(metafile) = parsed {
                    let filename = metafile.filename().to_string();
                    let entry = Indexed {
                        path: path.clone(),
                        metafile,
                    };
                    found.insert((folder.to_owned(), filename), entry);
                }
            }
        }

        found
    }

    fn indexed_at(&self, path: &str) -> Option<Indexed> {
        let content = self.content_of(path)?;
        let name = content.name_when_enabled().to_owned();

        self.indexed().remove(&(content.folder.to_owned(), name))
    }

    fn sha512_of(&self, path: &str) -> Option<&str> {
        match self.files.current.get(path)? {
            FileContents::Download { checksums, .. } => checksums.get(ChecksumAlgorithm::Sha512),
            _ => Some(&self.installed.get(path)?.sha512),
        }
    }

    fn entry(&self, path: &str, content: &Content, indexed: Option<&Indexed>) -> Entry {
        let installed = self.installed.get(path);
        let base = content.name_when_enabled();
        let source = indexed
            .and_then(|indexed| source_of(&indexed.metafile))
            .or_else(|| {
                let found = self.identified.get(self.sha512_of(path)?)?;

                Some(modrinth_source(&found.project, &found.version))
            });

        let declared = installed.and_then(|jar| jar.name.clone());
        let name = match &source {
            Some(_) => base.to_owned(),
            None => declared.clone().unwrap_or_else(|| base.to_owned()),
        };
        let kind = match source {
            Some(_) => EntryKind::Addon,
            None => EntryKind::File,
        };
        let mut entry = Entry::new(EntryId(path.to_owned()), kind, name);
        entry.folder = content.folder.to_owned();
        entry.node = Addon::NODE_NAME;
        entry.is_disabled = content.file_name != base;
        entry.version = installed.and_then(|jar| jar.version.clone());
        entry.source = Some(EntrySource::Addon(match &source {
            Some(source) => source.kind(),
            None => AddonKind::File,
        }));
        if let Some(AddonSource::Modrinth(found)) = &source {
            entry.modrinth = Some(ModrinthRef {
                project: found.id.clone(),
                version_id: found.version.clone(),
                sha512: self.sha512_of(path).map(str::to_owned),
                loader: None,
            });
            entry.version_field = Some("version");
        }
        entry.addon = source;
        entry.details = [
            (
                "file",
                Some(format!("{}/{}", content.folder, content.file_name)),
            ),
            ("name in jar", declared),
            ("version in jar", entry.version.clone()),
        ]
        .into_iter()
        .filter_map(|(label, value)| Some((label, value?)))
        .collect();
        entry.actions = Actions {
            remove: true,
            update: entry.modrinth.is_some(),
            ..Actions::NONE
        };

        entry
    }

    fn check_free(&self, path: &str) -> Result<(), EditError> {
        let taken = [path.to_owned(), format!("{path}{DISABLED_SUFFIX}")];

        match taken
            .iter()
            .any(|path| self.files.current.contains_key(path))
        {
            true => Err(EditError::AlreadyExists(path.to_owned())),
            false => Ok(()),
        }
    }

    fn free_metafile(&self, folder: &str, name: &str) -> String {
        let plain: String = name
            .chars()
            .map(|letter| match letter {
                'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' => letter.to_ascii_lowercase(),
                _ => '-',
            })
            .collect();
        let index = self.index_folder(folder);
        let mut path = format!("{index}/{plain}{METAFILE_SUFFIX}");
        let mut number = 1;
        while self.files.current.contains_key(&path) {
            number += 1;
            path = format!("{index}/{plain}-{number}{METAFILE_SUFFIX}");
        }

        path
    }

    fn add_metafile(&mut self, folder: &str, addon: &NewAddon) -> Result<(), EditError> {
        let path = self.free_metafile(folder, &addon.name);
        let text = metafile::written(addon)?;
        self.files.current.insert(path, FileContents::Text(text));

        Ok(())
    }

    fn add(&mut self, place: &Place, addon: &NewAddon) -> Result<EntryId, EditError> {
        let download = addon.download.as_ref().ok_or(EditError::Unsupported)?;
        check_project_is_new(&self.entries(), addon)?;
        let name = file_name(&download.file_name)?;
        let folder = match place {
            Place::End => addon.folder.to_owned(),
            place => folder_at(&self.entries(), place)?,
        };
        if !CONTENT_FOLDERS.contains(&folder.as_str()) {
            return Err(EditError::Invalid(format!(
                "an instance keeps what you add in {}",
                CONTENT_FOLDERS.join(", ")
            )));
        }
        let path = joined(&joined(&self.game_folder, &folder), name);
        self.check_free(&path)?;
        self.files.current.insert(
            path.clone(),
            FileContents::Download {
                url: download.url.clone(),
                checksums: download.checksums.clone(),
                stored: None,
            },
        );
        self.add_metafile(&folder, addon)?;

        Ok(EntryId(path))
    }

    fn remove(&mut self, id: &EntryId) -> Result<(), EditError> {
        self.content_of(&id.0).ok_or(EditError::Unsupported)?;
        let indexed = self.indexed_at(&id.0);
        self.files
            .current
            .remove(&id.0)
            .ok_or(EditError::NoSuchEntry)?;
        let other_state = match id.0.strip_suffix(DISABLED_SUFFIX) {
            Some(enabled) => enabled.to_owned(),
            None => format!("{}{DISABLED_SUFFIX}", id.0),
        };
        if let Some(indexed) = indexed {
            if !self.files.current.contains_key(&other_state) {
                self.files.current.remove(&indexed.path);
            }
        }

        Ok(())
    }

    fn set_version(&mut self, id: &EntryId, release: &Release) -> Result<EntryId, EditError> {
        let content = self.content_of(&id.0).ok_or(EditError::Unsupported)?;
        let folder = content.folder.to_owned();
        let is_disabled = content.file_name != content.name_when_enabled();
        let indexed = self.indexed_at(&id.0);
        let entry = Entry::find(&self.entries(), id).ok_or(EditError::NoSuchEntry)?;
        let held = entry.modrinth.ok_or(EditError::Unsupported)?;

        let name = file_name(&release.file_name)?;
        let suffix = if is_disabled { DISABLED_SUFFIX } else { "" };
        let path = format!("{}/{folder}/{name}{suffix}", self.game_folder);
        if path != id.0 {
            self.check_free(&path)?;
        }
        let checksums = metafile::checksums_of(release)?;
        self.files.current.remove(&id.0);
        self.files.current.insert(
            path.clone(),
            FileContents::Download {
                url: release.url.clone(),
                checksums,
                stored: None,
            },
        );
        match indexed {
            Some(indexed) => {
                let text = self.files.text(&indexed.path).unwrap_or_default();
                let text = metafile::with_release(text, release)?;
                self.files
                    .current
                    .insert(indexed.path, FileContents::Text(text));
            }
            None => {
                let title = self
                    .installed
                    .get(&id.0)
                    .and_then(|jar| jar.name.as_deref())
                    .unwrap_or(&entry.name)
                    .to_owned();
                let at = self.free_metafile(&folder, &title);
                let text = metafile::of_release(&held.project, &title, release)?;
                self.files.current.insert(at, FileContents::Text(text));
            }
        }

        Ok(EntryId(path))
    }
}

fn modrinth_source(project: &str, version: &str) -> AddonSource {
    AddonSource::Modrinth(ModrinthAddon {
        id: project.to_owned(),
        version: Some(version.to_owned()),
        loader: None,
        files: Vec::new(),
    })
}

fn source_of(metafile: &PackwizListedMetafile) -> Option<AddonSource> {
    Some(match metafile {
        PackwizListedMetafile::ByUrl(metafile) => {
            let found = metafile.update.as_ref()?.modrinth.as_ref()?;

            modrinth_source(&found.mod_id, &found.version)
        }
        PackwizListedMetafile::OnCurseForge(metafile) => AddonSource::CurseForge(CurseForgeAddon {
            project: metafile.update.curseforge.project_id.to_string(),
            version: Some(metafile.file_id().to_string()),
        }),
    })
}

impl PackDocument for InstanceDocument {
    fn header(&self) -> PackHeader {
        self.header.clone()
    }

    fn entries(&self) -> Vec<Entry> {
        let indexed = self.indexed();
        let files = self
            .files
            .current
            .keys()
            .filter_map(|path| {
                let content = self.content_of(path)?;
                let key = (
                    content.folder.to_owned(),
                    content.name_when_enabled().to_owned(),
                );

                Some(self.entry(path, &content, indexed.get(&key)))
            })
            .collect();

        in_directories(files)
    }

    fn pack_entry(&self) -> Entry {
        let mut entry = Entry::new(
            EntryId::of_the_pack(),
            EntryKind::Pack,
            self.header.name.clone(),
        );
        entry.takes = vec![Addon::NODE_NAME];
        entry.details = self.header.version_details();

        entry
    }

    fn holds_only_downloads(&self) -> bool {
        true
    }

    fn can_be_saved_as(&self) -> bool {
        false
    }

    fn warning_before_editing(&self) -> Option<&'static str> {
        self.warning
    }

    fn side_choices(&self) -> &'static [Option<Side>] {
        &[]
    }

    fn listed_checksums(&self) -> &'static [ChecksumAlgorithm] {
        &[ChecksumAlgorithm::Sha512]
    }

    fn hashes_to_identify(&self) -> Vec<String> {
        let indexed = self.indexed();

        self.files
            .current
            .keys()
            .filter(|path| {
                self.content_of(path).is_some_and(|content| {
                    let key = (
                        content.folder.to_owned(),
                        content.name_when_enabled().to_owned(),
                    );

                    !indexed.contains_key(&key)
                })
            })
            .filter_map(|path| self.sha512_of(path))
            .filter(|hash| !self.identified.contains_key(*hash))
            .map(str::to_owned)
            .collect()
    }

    fn identify_files(&mut self, by_sha512: &HashMap<String, ModrinthFile>) {
        for hash in self.hashes_to_identify() {
            if let Some(found) = by_sha512.get(&hash) {
                self.identified.insert(hash, found.clone());
            }
        }
    }

    fn apply(&mut self, edit: &Edit) -> Result<Option<EntryId>, EditError> {
        Ok(match edit {
            Edit::Add { place, addon } => Some(self.add(place, addon)?),
            Edit::Remove { id } => {
                self.remove(id)?;
                None
            }
            Edit::SetVersion { id, release } => Some(self.set_version(id, release)?),
            Edit::Move { .. }
            | Edit::SetSide { .. }
            | Edit::AddNode { .. }
            | Edit::SetField { .. }
            | Edit::ClearVersion { .. }
            | Edit::Pin { .. } => return Err(EditError::Unsupported),
        })
    }

    fn changes(&self) -> Vec<FileChange> {
        self.files.changes(&[])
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
