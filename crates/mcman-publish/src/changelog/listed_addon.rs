use mcman_model::{
    addons::{hangar::HangarAddon, install::InstallKind, AddonSource},
    target::{DeclaredAs, ResolvedTarget, TargetEntry},
};
use mcman_resolve::{
    downloads::EntryDownloads,
    file_name::FileName,
    identified::{IdentifiedFile, IdentifiedFiles},
};

mod likeness;

pub(super) struct ListedAddon<'a> {
    entry: &'a TargetEntry,
    downloads: EntryDownloads,
    title: String,
    page: Option<String>,
}

impl<'a> ListedAddon<'a> {
    pub fn all_in(target: &'a ResolvedTarget, identified: &IdentifiedFiles) -> Vec<Self> {
        target
            .entries
            .iter()
            .filter_map(|entry| Self::of(entry, identified))
            .collect()
    }

    fn of(entry: &'a TargetEntry, identified: &IdentifiedFiles) -> Option<Self> {
        let downloads = EntryDownloads::of(&entry.resolved);
        if !Self::lists(entry, &downloads) {
            return None;
        }
        let found = downloads.main().and_then(|main| identified.of(main));
        let page = found
            .map(IdentifiedFile::page)
            .or_else(|| page_of(&downloads, entry.declared_addon()));
        let title = title_of(entry, &downloads, found);

        Some(Self {
            entry,
            downloads,
            title,
            page,
        })
    }

    fn lists(entry: &TargetEntry, downloads: &EntryDownloads) -> bool {
        match &entry.declared_as {
            DeclaredAs::Use => entry
                .declared_addon()
                .is_some_and(AddonSource::is_pinned_by_lockfile),
            DeclaredAs::Include(_) => entry.resolved.downloads().next().is_some(),
            DeclaredAs::Package(_) => !downloads.files.is_empty() || downloads.commit.is_some(),
        }
    }

    pub fn version(&self) -> Option<String> {
        self.downloads.version(self.entry.declared_addon())
    }

    pub fn file_name(&self) -> Option<&str> {
        self.downloads.file_name()
    }

    pub fn sort_key(&self) -> String {
        self.title.to_lowercase()
    }

    pub fn linked_title(&self) -> String {
        match &self.page {
            Some(page) => format!("[{}](<{page}>)", escaped(&self.title)),
            None => escaped(&self.title),
        }
    }

    pub fn line(&self) -> String {
        match self.downloads.version_label(self.entry.declared_addon()) {
            Some(version) => format!("{} {}", self.linked_title(), escaped(&version)),
            None => self.linked_title(),
        }
    }
}

pub(super) fn escaped(text: &str) -> String {
    text.chars()
        .flat_map(|letter| {
            let escape = "\\`*_[]~<>".contains(letter).then_some('\\');
            escape.into_iter().chain([letter])
        })
        .collect()
}

fn title_of(
    entry: &TargetEntry,
    downloads: &EntryDownloads,
    found: Option<&IdentifiedFile>,
) -> String {
    let given = entry.meta.display_name.clone();
    if let DeclaredAs::Package(package) = &entry.declared_as {
        return given.unwrap_or_else(|| package.name.clone());
    }
    let declared = entry.declared_addon();

    given
        .or_else(|| found.and_then(IdentifiedFile::title).map(str::to_owned))
        .or_else(|| match declared {
            Some(AddonSource::GitHub(_) | AddonSource::Spigot(_)) => None,
            declared => declared.and_then(title_of_source),
        })
        .or_else(|| downloads.project_in_name.clone())
        .or_else(|| declared.map(AddonSource::name))
        .unwrap_or_default()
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
        Some(AddonSource::Hangar(_)) => HangarAddon::page_of_file(&downloads.main()?.url),
        Some(source) => source.page(),
        None => declared?.page(),
    };

    page.map(String::from)
}
