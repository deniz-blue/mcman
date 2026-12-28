use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{install::InstallKind, AddonSource},
    lockfile::LockedTarget,
    package::{
        source::{
            curseforge::CurseForgeOrigin, download::Download, modrinth::ModrinthOrigin, PinnedInput,
        },
        ResolvedPackage,
    },
};
use mcman_types::Side;
use url::Url;

use crate::{
    diff::{
        file_name::{differing_parts, FileName},
        Compared, Found,
    },
    resolve::EntryName,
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
    contents: Vec<Content>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct AddonIdentity {
    kind: &'static str,
    key: String,
}

#[derive(Clone, Debug)]
enum Content {
    Download(Download),
    Commit(String),
    Archive(String),
    LocalFile(String),
}

impl Content {
    fn is_same_as(&self, other: &Content) -> bool {
        match (self, other) {
            (Self::Download(one), Self::Download(other)) => one.is_same_file_as(other),
            (Self::Commit(one), Self::Commit(other))
            | (Self::Archive(one), Self::Archive(other))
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

    fn narrowed_away_from(&self, side: Side, state: &AddonState) -> bool {
        matches!(self, Self::Changed { before, after }
            if before.identity == state.identity
                && before.side.overlaps(side)
                && !after.side.overlaps(side))
    }

    fn widened_onto(&self, side: Side, state: &AddonState) -> bool {
        matches!(self, Self::Changed { before, after }
            if after.identity == state.identity
                && !before.side.overlaps(side)
                && after.side.overlaps(side))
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

    pub(crate) fn version_of(
        source: &AddonSource,
        folder: &RelativePath,
        packages: &[ResolvedPackage],
    ) -> Option<String> {
        let packages: Vec<&ResolvedPackage> = packages.iter().collect();

        Self::of_packages(Some(source), folder, &packages)?.version_label()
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
            matches!(content, Content::Download(_))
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

    fn of_packages(
        declared: Option<&AddonSource>,
        directory: &RelativePath,
        packages: &[&ResolvedPackage],
    ) -> Option<Self> {
        let package = packages.first()?;
        let downloads = Downloads::of(packages);
        let (identity, source) = downloads.identity(declared);
        let title = package
            .meta
            .display_name
            .clone()
            .or_else(|| downloads.title(declared))
            .unwrap_or_else(|| identity.key.clone());

        Some(Self {
            version: downloads.version(declared).or_else(|| commit_of(packages)),
            page: page_of(
                downloads.modrinth(),
                downloads.curseforge(),
                downloads.hosted.as_ref(),
                declared,
            ),
            source,
            folder: downloads.folder_under(directory),
            side: package.meta.side,
            identity,
            aliases: downloads.aliases(&title, declared),
            file_names: downloads.file_names,
            contents: contents_of(packages),
            title,
        })
    }

    fn declared_in(target: &LockedTarget) -> Vec<AddonState> {
        let addons = target
            .addons
            .iter()
            .filter(|addon| {
                !matches!(
                    addon.resolved,
                    AddonSource::File(_) | AddonSource::Folder(_)
                )
            })
            .filter_map(|addon| {
                let packages: Vec<&ResolvedPackage> = addon.packages.iter().collect();
                Self::of_packages(Some(&addon.resolved), &addon.directory, &packages)
            });

        let included = target.includes.iter().flat_map(|include| {
            include.packages.iter().filter_map(|package| {
                let is_archive = package
                    .inputs
                    .iter()
                    .any(|input| matches!(input, PinnedInput::Archive(_)));

                if is_archive {
                    let location = include.resolved.entry_name();
                    Some(Self::bundled_with(&location, &include.directory, package))
                } else if package.downloads().next().is_some() {
                    Self::of_packages(None, &include.directory, &[package])
                } else {
                    None
                }
            })
        });

        let declared = target.packages.iter().filter_map(|declared| {
            let packages: Vec<&ResolvedPackage> = declared.packages.iter().collect();
            let state = Self::of_packages(None, &declared.directory, &packages)?;
            let name = declared.resolved.name.clone();

            Some(AddonState {
                identity: identity("package", &name),
                aliases: vec![normalized(&name)],
                title: packages[0].meta.display_name.clone().unwrap_or(name),
                version: None,
                page: None,
                source: "package",
                ..state
            })
        });

        addons.chain(included).chain(declared).collect()
    }

    fn bundled_with(pack: &str, directory: &RelativePath, package: &ResolvedPackage) -> Self {
        let pack_name = pack.rsplit('/').next().unwrap_or(pack);
        let title = format!("Files bundled in {pack_name}");

        Self {
            identity: identity("bundled", format!("{pack} {}", package.meta.side)),
            aliases: Vec::new(),
            title,
            version: None,
            page: None,
            source: "pack",
            folder: directory.clone(),
            side: package.meta.side,
            file_names: Vec::new(),
            contents: package
                .inputs
                .iter()
                .filter_map(|input| match input {
                    PinnedInput::Archive(archive) => {
                        Some(Content::Archive(format!("{:?}", archive.checksums)))
                    }
                    _ => None,
                })
                .collect(),
        }
    }
}

impl Compared for AddonState {
    type Change = AddonChange;

    fn all_in(target: &LockedTarget) -> Vec<Self> {
        Self::declared_in(target)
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

    fn absorb_implied(found: &mut Vec<Found<'_, AddonChange>>) {
        let changes: Vec<AddonChange> = found.iter().map(|found| found.change.clone()).collect();
        let mut absorbed = Vec::new();

        for Found { change, targets } in found.iter_mut() {
            targets.retain(|target| {
                let side = target.kind.side();
                let implied_by = changes.iter().position(|other| match change {
                    AddonChange::Removed(state) => other.narrowed_away_from(side, state),
                    AddonChange::Added(state) => other.widened_onto(side, state),
                    AddonChange::Changed { .. } => false,
                });
                absorbed.extend(implied_by.map(|index| (index, *target)));

                implied_by.is_none()
            });
        }

        for (index, target) in absorbed {
            found[index].targets.push(target);
        }
    }
}

enum HostedFile {
    Modrinth {
        project: String,
    },
    GitHub {
        repository: String,
        tag: String,
    },
    Hangar {
        owner: String,
        project: String,
        version: String,
    },
}

impl HostedFile {
    fn of_url(url: &str) -> Option<Self> {
        let url = Url::parse(url).ok()?;
        let segments: Vec<&str> = url.path_segments()?.collect();

        match (url.host_str()?, segments.as_slice()) {
            ("cdn.modrinth.com", ["data", project, "versions", _, _]) => Some(Self::Modrinth {
                project: (*project).to_owned(),
            }),
            ("github.com", [owner, repository, "releases", "download", tag, _]) => {
                Some(Self::GitHub {
                    repository: format!("{owner}/{repository}"),
                    tag: (*tag).to_owned(),
                })
            }
            ("hangarcdn.papermc.io", ["plugins", owner, project, "versions", version, _, _]) => {
                Some(Self::Hangar {
                    owner: (*owner).to_owned(),
                    project: (*project).to_owned(),
                    version: (*version).to_owned(),
                })
            }
            _ => None,
        }
    }
}

struct Downloads<'a> {
    main: Option<&'a Download>,
    hosted: Option<HostedFile>,
    file_names: Vec<String>,
    project_in_name: Option<String>,
}

impl<'a> Downloads<'a> {
    fn of(packages: &[&'a ResolvedPackage]) -> Self {
        let downloads: Vec<&Download> = packages
            .iter()
            .flat_map(|package| package.downloads())
            .collect();
        let main = downloads
            .iter()
            .find(|download| download.modrinth.is_some() || download.curseforge.is_some())
            .or_else(|| downloads.first())
            .copied();
        let file_names = downloads
            .iter()
            .filter_map(|download| download.path.file_name())
            .map(str::to_owned)
            .collect();
        let project_in_name = main
            .and_then(|download| download.path.file_name())
            .map(|name| FileName::read(name).project.to_owned());

        Self {
            main,
            hosted: main.and_then(|download| HostedFile::of_url(&download.url)),
            file_names,
            project_in_name,
        }
    }

    fn modrinth(&self) -> Option<&'a ModrinthOrigin> {
        self.main.and_then(|download| download.modrinth.as_ref())
    }

    fn curseforge(&self) -> Option<&'a CurseForgeOrigin> {
        self.main.and_then(|download| download.curseforge.as_ref())
    }

    fn folder_under(&self, directory: &RelativePath) -> RelativePath {
        match self.main {
            Some(download) => directory.join(&download.path.parent().unwrap_or_default()),
            None => directory.clone(),
        }
    }

    fn identity(&self, declared: Option<&AddonSource>) -> (AddonIdentity, &'static str) {
        let project_in_name = self.project_in_name.as_deref();
        let by_origin = (self.modrinth(), self.curseforge(), &self.hosted, declared);

        match by_origin {
            (Some(origin), ..) => (identity("modrinth", &origin.project_id), "Modrinth"),
            (None, Some(origin), ..) => (
                identity("curseforge", origin.project_id.to_string()),
                "CurseForge",
            ),
            (None, None, Some(HostedFile::Modrinth { project }), _) => {
                (identity("modrinth", project), "Modrinth")
            }
            (None, None, Some(HostedFile::GitHub { repository, .. }), _) => (
                identity(
                    "github",
                    format!(
                        "{} {}",
                        repository.to_lowercase(),
                        project_in_name.unwrap_or_default()
                    ),
                ),
                "GitHub",
            ),
            (None, None, Some(HostedFile::Hangar { project, .. }), _) => {
                (identity("hangar", project.to_lowercase()), "Hangar")
            }
            (None, None, None, Some(declared)) => (
                identity_of_source(declared, project_in_name),
                declared.kind().source_name(),
            ),
            (None, None, None, None) => {
                (identity("file", project_in_name.unwrap_or_default()), "URL")
            }
        }
    }

    fn title(&self, declared: Option<&AddonSource>) -> Option<String> {
        self.modrinth()
            .map(|origin| origin.project_title.clone())
            .or_else(|| {
                self.curseforge()
                    .and_then(|origin| origin.project_title.clone())
            })
            .or_else(|| match declared {
                Some(AddonSource::GitHub(_) | AddonSource::Spigot(_)) => {
                    self.project_in_name.clone()
                }
                declared => declared.and_then(title_of_source),
            })
            .or_else(|| self.project_in_name.clone())
            .or_else(|| declared.map(AddonSource::name))
    }

    fn version(&self, declared: Option<&AddonSource>) -> Option<String> {
        declared
            .and_then(|declared| version_of_source(declared, self.main))
            .or_else(|| match &self.hosted {
                Some(HostedFile::GitHub { tag, .. }) => Some(tag.clone()),
                Some(HostedFile::Hangar { version, .. }) => Some(version.clone()),
                _ => None,
            })
    }

    fn aliases(&self, title: &str, declared: Option<&AddonSource>) -> Vec<String> {
        [
            Some(title.to_owned()),
            self.modrinth()
                .and_then(|origin| origin.project_slug.clone()),
            self.project_in_name.clone(),
            declared.and_then(title_of_source),
        ]
        .into_iter()
        .flatten()
        .map(|alias| normalized(&alias))
        .filter(|alias| !alias.is_empty())
        .collect()
    }
}

fn contents_of(packages: &[&ResolvedPackage]) -> Vec<Content> {
    packages
        .iter()
        .flat_map(|package| &package.inputs)
        .flat_map(|input| match input {
            PinnedInput::Download(download) => vec![Content::Download(download.clone())],
            PinnedInput::Git(git) => vec![Content::Commit(git.commit.clone())],
            PinnedInput::Text(text) => vec![Content::LocalFile(text.contents.clone())],
            PinnedInput::Archive(archive) => {
                vec![Content::Archive(format!("{:?}", archive.checksums))]
            }
            PinnedInput::Folder(folder) => folder
                .files
                .iter()
                .map(|file| Content::LocalFile(format!("{:?}", file.checksums)))
                .collect(),
        })
        .collect()
}

fn commit_of(packages: &[&ResolvedPackage]) -> Option<String> {
    let mut inputs = packages.iter().flat_map(|package| &package.inputs);

    inputs.find_map(|input| match input {
        PinnedInput::Git(git) => Some(git.commit.chars().take(7).collect()),
        _ => None,
    })
}

fn identity(kind: &'static str, key: impl Into<String>) -> AddonIdentity {
    AddonIdentity {
        kind,
        key: key.into(),
    }
}

fn identity_of_source(source: &AddonSource, project_in_name: Option<&str>) -> AddonIdentity {
    let file = project_in_name.unwrap_or_default();

    match source {
        AddonSource::Modrinth(addon) => identity("modrinth", &addon.id),
        AddonSource::CurseForge(addon) => identity("curseforge", &addon.project),
        AddonSource::Hangar(addon) => identity("hangar", addon.project.to_lowercase()),
        AddonSource::Spigot(addon) => identity("spigot", &addon.resource),
        AddonSource::GitHub(addon) => identity(
            "github",
            format!("{} {file}", addon.repository.to_lowercase()),
        ),
        AddonSource::Maven(addon) => identity(
            "maven",
            format!(
                "{}:{}:{}",
                addon.group,
                addon.artifact,
                addon.classifier.as_deref().unwrap_or_default()
            ),
        ),
        AddonSource::Jenkins(addon) => {
            identity("jenkins", format!("{} {} {file}", addon.url, addon.job))
        }
        AddonSource::PaperMc(addon) => identity("papermc", &addon.project),
        AddonSource::Fabric(addon) => identity("fabric", addon.install.name()),
        AddonSource::NeoForge(addon) => identity("neoforge", addon.install.name()),
        AddonSource::Forge(addon) => identity("forge", addon.install.name()),
        AddonSource::BuildTools(_) => identity("buildtools", "server"),
        AddonSource::Git(addon) => identity("git", format!("{} {}", addon.url, addon.path)),
        AddonSource::Download(_) | AddonSource::File(_) | AddonSource::Folder(_) => {
            identity("file", file)
        }
    }
}

fn title_of_source(source: &AddonSource) -> Option<String> {
    match source {
        AddonSource::Modrinth(addon) => Some(addon.id.clone()),
        AddonSource::CurseForge(addon) => Some(addon.project.clone()),
        AddonSource::Hangar(addon) => Some(addon.project.clone()),
        AddonSource::Spigot(addon) => Some(addon.resource.clone()),
        AddonSource::GitHub(addon) => addon.repository.rsplit('/').next().map(str::to_owned),
        AddonSource::Maven(addon) => Some(FileName::read(&addon.artifact).project.to_owned()),
        AddonSource::Jenkins(addon) => addon.job.rsplit('/').next().map(str::to_owned),
        AddonSource::PaperMc(addon) => Some(capitalized(&addon.project)),
        AddonSource::Fabric(addon) => Some(match addon.install {
            InstallKind::Server => "Fabric server launcher".to_owned(),
            InstallKind::Client => "Fabric client".to_owned(),
        }),
        AddonSource::NeoForge(addon) => Some(format!("NeoForge {}", addon.install.name())),
        AddonSource::Forge(addon) => Some(format!("Forge {}", addon.install.name())),
        AddonSource::BuildTools(addon) => Some(addon.software.title().to_owned()),
        AddonSource::Git(addon) => addon
            .url
            .trim_end_matches('/')
            .trim_end_matches(".git")
            .rsplit('/')
            .next()
            .map(str::to_owned),
        AddonSource::Download(_) | AddonSource::File(_) | AddonSource::Folder(_) => None,
    }
}

fn version_of_source(source: &AddonSource, main: Option<&Download>) -> Option<String> {
    let version = source.version()?;

    match source {
        AddonSource::Modrinth(_) => main
            .and_then(|download| download.modrinth.as_ref())
            .is_none_or(|origin| origin.version_id != version)
            .then(|| version.to_owned()),
        AddonSource::CurseForge(_) | AddonSource::Spigot(_) | AddonSource::Git(_) => None,
        AddonSource::PaperMc(addon) => Some(match &addon.version {
            Some(game) => format!("{game} build {version}"),
            None => format!("build {version}"),
        }),
        AddonSource::BuildTools(addon) => Some(match &addon.version {
            Some(game) => format!("{game} build {version}"),
            None => format!("build {version}"),
        }),
        AddonSource::Jenkins(_) => Some(format!("build {version}")),
        _ => Some(version.to_owned()),
    }
}

fn page_of(
    modrinth: Option<&ModrinthOrigin>,
    curseforge: Option<&CurseForgeOrigin>,
    hosted: Option<&HostedFile>,
    declared: Option<&AddonSource>,
) -> Option<String> {
    if let Some(origin) = modrinth {
        let project = origin.project_slug.as_ref().unwrap_or(&origin.project_id);
        return Some(format!("https://modrinth.com/project/{project}"));
    }
    if let Some(origin) = curseforge {
        return Some(format!(
            "https://www.curseforge.com/projects/{}",
            origin.project_id
        ));
    }

    match (hosted, declared) {
        (Some(HostedFile::Modrinth { project }), _) => {
            Some(format!("https://modrinth.com/project/{project}"))
        }
        (Some(HostedFile::GitHub { repository, .. }), _) => {
            Some(format!("https://github.com/{repository}"))
        }
        (Some(HostedFile::Hangar { owner, project, .. }), _) => {
            Some(format!("https://hangar.papermc.io/{owner}/{project}"))
        }
        (None, Some(AddonSource::Jenkins(addon))) => Some(format!(
            "{}/job/{}",
            addon.url.trim_end_matches('/'),
            addon.job.replace('/', "/job/")
        )),
        (None, Some(AddonSource::Spigot(addon))) => Some(format!(
            "https://www.spigotmc.org/resources/{}/",
            addon.resource
        )),
        (None, Some(AddonSource::PaperMc(addon))) => {
            Some(format!("https://papermc.io/software/{}", addon.project))
        }
        (None, Some(AddonSource::Git(addon))) => {
            addon.url.starts_with("http").then(|| addon.url.clone())
        }
        _ => None,
    }
}

fn capitalized(word: &str) -> String {
    let mut letters = word.chars();

    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

fn normalized(name: &str) -> String {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|letter| letter.to_ascii_lowercase())
        .collect()
}
