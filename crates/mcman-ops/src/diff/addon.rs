use mcman_io::{checksum::Checksums, relative_path::RelativePath};
use mcman_model::{
    addons::{
        curseforge::CurseForgeAddon, download::DownloadAddon, hangar::HangarAddon,
        install::InstallKind, modrinth::ModrinthAddon, AddonSource,
    },
    lockfile::{Entry, File},
    manifest::PackFormat,
    target::{DeclaredAs, ResolvedTarget, TargetEntry},
};
use mcman_types::Side;

use crate::diff::{identity::AddonIdentity, Compared};
use mcman_resolve::{
    downloads::EntryDownloads,
    file_name::{differing_parts, FileName},
    identified::{IdentifiedFile, IdentifiedFiles},
    reuse::EntryName,
};

#[derive(Clone, Debug)]
pub struct AddonState {
    pub title: String,
    pub version: Option<String>,
    pub page: Option<String>,
    pub source: &'static str,
    pub folder: RelativePath,
    pub side: Side,
    identity: AddonIdentity,
    file_names: Vec<String>,
    aliases: Vec<String>,
    contents: Vec<AddonContent>,
}

#[derive(Clone, Debug)]
enum AddonContent {
    Download(DownloadAddon),
    Commit(String),
    Archive(Checksums),
    LocalFile(Checksums),
}

impl AddonContent {
    fn is_same_as(&self, other: &AddonContent) -> bool {
        match (self, other) {
            (Self::Download(one), Self::Download(other)) => one.is_same_file_as(other),
            (Self::Commit(one), Self::Commit(other)) => one == other,
            (Self::Archive(one), Self::Archive(other))
            | (Self::LocalFile(one), Self::LocalFile(other)) => one == other,
            _ => false,
        }
    }
}

impl PartialEq for AddonState {
    fn eq(&self, other: &Self) -> bool {
        self.identity == other.identity
            && self.title == other.title
            && self.version == other.version
            && self.folder == other.folder
            && self.side == other.side
            && self.source == other.source
            && self.has_same_files_as(other)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum AddonChange {
    Added(AddonState),
    Removed(AddonState),
    Changed {
        before: Box<AddonState>,
        after: Box<AddonState>,
    },
}

impl AddonChange {
    pub fn current(&self) -> &AddonState {
        match self {
            Self::Added(state) | Self::Removed(state) => state,
            Self::Changed { after, .. } => after,
        }
    }
}

impl AddonState {
    pub fn has_same_files_as(&self, other: &AddonState) -> bool {
        self.contents.len() == other.contents.len()
            && self
                .contents
                .iter()
                .all(|content| other.contents.iter().any(|held| content.is_same_as(held)))
    }

    pub fn version_label(&self) -> Option<String> {
        self.version.clone().or_else(|| {
            let file_name = self.file_names.first()?;
            FileName::read(file_name).version.map(str::to_owned)
        })
    }

    pub fn version_step(before: &AddonState, after: &AddonState) -> Option<(String, String)> {
        match (&before.version, &after.version) {
            (Some(old), Some(new)) if old != new => Some((old.clone(), new.clone())),
            _ => differing_parts(before.file_names.first()?, after.file_names.first()?),
        }
    }

    fn differs_from(&self, after: &AddonState) -> bool {
        !self.has_same_files_as(after)
            || self.folder != after.folder
            || self.side != after.side
            || self.source != after.source
    }

    fn shares_a_file_with(&self, other: &AddonState) -> bool {
        self.contents.iter().any(|content| {
            matches!(content, AddonContent::Download(_))
                && other.contents.iter().any(|held| content.is_same_as(held))
        })
    }

    fn shares_an_alias_with(&self, other: &AddonState) -> bool {
        self.folder == other.folder
            && self
                .aliases
                .iter()
                .any(|alias| other.aliases.contains(alias))
    }

    fn of_downloads(
        declared: Option<&AddonSource>,
        entry: &TargetEntry,
        identified: &IdentifiedFiles,
    ) -> Self {
        let downloads = EntryDownloads::of(&entry.resolved);
        let listed = declared.or_else(|| entry.addon_of_output_file(0));
        let found = downloads.main.as_ref().and_then(|main| identified.of(main));
        let (identity, source) = identity_of(&downloads, listed, declared);
        let title = entry
            .meta
            .display_name
            .clone()
            .or_else(|| found.and_then(IdentifiedFile::title).map(str::to_owned))
            .or_else(|| title_of(&downloads, declared))
            .unwrap_or_default();

        Self {
            version: downloads.version(declared),
            page: found
                .map(IdentifiedFile::page)
                .or_else(|| page_of(&downloads, declared)),
            source,
            folder: downloads.folder_under(&entry.directory),
            side: entry.meta.side(),
            identity,
            aliases: aliases_of(&downloads, &title, found, declared),
            file_names: downloads.file_names,
            contents: contents_of(&entry.resolved),
            title,
        }
    }

    fn of_entry(entry: &TargetEntry, identified: &IdentifiedFiles) -> Option<Self> {
        match &entry.declared_as {
            DeclaredAs::Use => {
                let addon = entry.resolved.addon.as_ref()?;

                addon
                    .is_pinned_by_lockfile()
                    .then(|| Self::of_downloads(Some(addon), entry, identified))
            }
            DeclaredAs::Include(include) => {
                if entry.resolved.downloads().next().is_some() {
                    Some(Self::of_downloads(None, entry, identified))
                } else {
                    matches!(include.kind(), PackFormat::Mrpack | PackFormat::CurseForge)
                        .then(|| Self::bundled_with(&include.entry_name(), entry))
                }
            }
            DeclaredAs::Package(package) => {
                let name = package.name.clone();

                Some(Self {
                    identity: AddonIdentity::Package(name.clone()),
                    aliases: vec![normalized(&name)],
                    title: entry.meta.display_name.clone().unwrap_or(name),
                    version: None,
                    page: None,
                    source: "package",
                    ..Self::of_downloads(None, entry, identified)
                })
            }
        }
    }

    fn bundled_with(pack: &str, entry: &TargetEntry) -> Self {
        let pack_name = pack.rsplit('/').next().unwrap_or(pack);
        let title = format!("Files bundled in {pack_name}");
        let pack_files = entry.resolved.input.values().flat_map(|it| &it.output);

        Self {
            identity: AddonIdentity::Bundled {
                pack: pack.to_owned(),
                side: entry.meta.side(),
            },
            aliases: Vec::new(),
            title,
            version: None,
            page: None,
            source: "pack",
            folder: entry.directory.clone(),
            side: entry.meta.side(),
            file_names: Vec::new(),
            contents: pack_files
                .filter_map(|file| file.checksums.clone())
                .map(AddonContent::Archive)
                .collect(),
        }
    }
}

impl Compared for AddonState {
    type Change = AddonChange;

    fn all_in(target: &ResolvedTarget, identified: &IdentifiedFiles) -> Vec<Self> {
        target
            .entries
            .iter()
            .filter_map(|entry| Self::of_entry(entry, identified))
            .collect()
    }

    fn changes(before: Vec<Self>, after: Vec<Self>) -> Vec<AddonChange> {
        let mut removed: Vec<Option<AddonState>> = before.into_iter().map(Some).collect();
        let mut added: Vec<Option<AddonState>> = after.into_iter().map(Some).collect();
        let mut changes = Vec::new();
        let passes: [fn(&AddonState, &AddonState) -> bool; 5] = [
            |old, new| old == new,
            |old, new| old.identity == new.identity && old.folder == new.folder,
            |old, new| old.identity == new.identity,
            AddonState::shares_a_file_with,
            AddonState::shares_an_alias_with,
        ];

        for is_match in passes {
            for slot in &mut removed {
                let Some(old) = slot else { continue };
                let found = added
                    .iter_mut()
                    .find(|new| new.as_ref().is_some_and(|new| is_match(old, new)));

                if let Some(new) = found.and_then(Option::take) {
                    if old.differs_from(&new) {
                        changes.push(AddonChange::Changed {
                            before: Box::new(old.clone()),
                            after: Box::new(new),
                        });
                    }
                    *slot = None;
                }
            }
        }

        changes.extend(added.into_iter().flatten().map(AddonChange::Added));
        changes.extend(removed.into_iter().flatten().map(AddonChange::Removed));

        changes
    }

    fn is_subject_of(&self, change: &AddonChange) -> bool {
        match change {
            AddonChange::Added(state) | AddonChange::Removed(state) => {
                self.identity == state.identity
            }
            AddonChange::Changed { before, after } => {
                self.identity == before.identity || self.identity == after.identity
            }
        }
    }
}

fn identity_of(
    downloads: &EntryDownloads,
    listed: Option<&AddonSource>,
    declared: Option<&AddonSource>,
) -> (AddonIdentity, &'static str) {
    let file = downloads.project_in_name.as_deref().unwrap_or_default();
    let of_the_project = listed.and_then(|addon| project_of(addon, downloads));
    let found = of_the_project
        .as_ref()
        .or(downloads.source_in_url.as_ref())
        .or(declared);

    match found {
        Some(source) => (
            AddonIdentity::of_source(source, file),
            source.kind().source_name(),
        ),
        None => (AddonIdentity::File(file.to_owned()), "URL"),
    }
}

fn project_of(addon: &AddonSource, downloads: &EntryDownloads) -> Option<AddonSource> {
    if let AddonSource::Modrinth(declared) = addon {
        let exact = ModrinthAddon::of_file_url(&downloads.main.as_ref()?.url);
        let id = exact.map_or_else(|| declared.id.clone(), |exact| exact.id);

        return Some(AddonSource::Modrinth(ModrinthAddon::new(id, None)));
    }
    let AddonSource::CurseForge(declared) = addon else {
        return None;
    };

    Some(AddonSource::CurseForge(CurseForgeAddon {
        project: declared.project.clone(),
        version: None,
        channel: None,
    }))
}

fn title_of(downloads: &EntryDownloads, declared: Option<&AddonSource>) -> Option<String> {
    match declared {
        Some(AddonSource::GitHub(_) | AddonSource::Spigot(_)) => downloads.project_in_name.clone(),
        declared => declared.and_then(title_of_source),
    }
    .or_else(|| downloads.project_in_name.clone())
    .or_else(|| declared.map(AddonSource::name))
}

fn aliases_of(
    downloads: &EntryDownloads,
    title: &str,
    found: Option<&IdentifiedFile>,
    declared: Option<&AddonSource>,
) -> Vec<String> {
    let slug = if let Some(IdentifiedFile::Modrinth { project, .. }) = found {
        Some(project.slug.clone())
    } else {
        None
    };

    [
        Some(title.to_owned()),
        slug,
        downloads.project_in_name.clone(),
        declared.and_then(title_of_source),
    ]
    .into_iter()
    .flatten()
    .map(|alias| normalized(&alias))
    .filter(|alias| !alias.is_empty())
    .collect()
}

/// What was read to make the entry, or else the files it is.
fn contents_of(entry: &Entry) -> Vec<AddonContent> {
    let commit = match &entry.addon {
        Some(AddonSource::Git(git)) => git.rev.clone().map(AddonContent::Commit),
        _ => None,
    };
    let held: Vec<AddonContent> = if entry.input.is_empty() {
        entry.output.iter().filter_map(content_of).collect()
    } else {
        entry.input.values().flat_map(contents_of).collect()
    };

    commit.into_iter().chain(held).collect()
}

fn content_of(file: &File) -> Option<AddonContent> {
    match file.download() {
        Some(download) => Some(AddonContent::Download(download)),
        None => file.checksums.clone().map(AddonContent::LocalFile),
    }
}

fn title_of_source(source: &AddonSource) -> Option<String> {
    match source {
        AddonSource::Modrinth(_)
        | AddonSource::CurseForge(_)
        | AddonSource::Hangar(_)
        | AddonSource::Spigot(_) => Some(source.name()),
        AddonSource::GitHub(addon) => Some(addon.repository.name().to_owned()),
        AddonSource::Maven(addon) => Some(FileName::read(&addon.artifact).project.to_owned()),
        AddonSource::Jenkins(addon) => addon.job.rsplit('/').next().map(str::to_owned),
        AddonSource::PaperMc(addon) => Some(addon.title()),
        AddonSource::Fabric(addon) => Some(match addon.install {
            InstallKind::Server => "Fabric server launcher".to_owned(),
            InstallKind::Client => "Fabric client".to_owned(),
        }),
        AddonSource::NeoForge(addon) => Some(format!("NeoForge {}", addon.install.name())),
        AddonSource::Forge(addon) => Some(format!("Forge {}", addon.install.name())),
        AddonSource::BuildTools(addon) => Some(addon.software.title().to_owned()),
        AddonSource::Git(addon) => Some(addon.repository_name().to_owned()),
        AddonSource::Download(_) | AddonSource::File(_) | AddonSource::Folder(_) => None,
    }
}

fn page_of(downloads: &EntryDownloads, declared: Option<&AddonSource>) -> Option<String> {
    let page = match &downloads.source_in_url {
        Some(AddonSource::Hangar(_)) => HangarAddon::page_of_file(&downloads.main.as_ref()?.url),
        Some(source) => source.page(),
        None => declared?.page(),
    };

    page.map(String::from)
}

fn normalized(name: &str) -> String {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|letter| letter.to_ascii_lowercase())
        .collect()
}
