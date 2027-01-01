use crate::file_name::FileName;
use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{
        download::DownloadAddon, git::abbreviated_commit, modrinth::looks_like_version_id,
        AddonSource,
    },
    lockfile::Entry,
};

fn source_of_file_at(url: &str) -> Option<AddonSource> {
    let source: AddonSource = url.parse().ok()?;
    let names_a_file = match &source {
        AddonSource::Modrinth(_) | AddonSource::Hangar(_) => source.version().is_some(),
        AddonSource::GitHub(addon) => addon.asset.is_some(),
        _ => false,
    };

    names_a_file.then_some(source)
}

pub struct EntryDownloads {
    pub main: Option<DownloadAddon>,
    pub source_in_url: Option<AddonSource>,
    pub file_names: Vec<String>,
    pub project_in_name: Option<String>,
    pub commit: Option<String>,
}

impl EntryDownloads {
    pub fn of(entry: &Entry) -> Self {
        let downloads: Vec<DownloadAddon> =
            entry.downloads().chain(entry.input_downloads()).collect();
        let file_names = downloads
            .iter()
            .filter_map(|download| download.path.file_name())
            .map(str::to_owned)
            .collect();
        let main = downloads.into_iter().next();
        let project_in_name = main
            .as_ref()
            .and_then(|download| download.path.file_name())
            .map(|name| FileName::read(name).project.to_owned());

        Self {
            source_in_url: main
                .as_ref()
                .and_then(|download| source_of_file_at(&download.url)),
            main,
            file_names,
            project_in_name,
            commit: commit_of(entry),
        }
    }

    pub fn folder_under(&self, directory: &RelativePath) -> RelativePath {
        match &self.main {
            Some(download) => directory.join(&download.path.parent().unwrap_or_default()),
            None => directory.clone(),
        }
    }

    pub fn version(&self, declared: Option<&AddonSource>) -> Option<String> {
        declared
            .and_then(version_of_source)
            .or_else(|| match &self.source_in_url {
                Some(AddonSource::Modrinth(_)) | None => None,
                Some(source) => source.version().map(str::to_owned),
            })
            .or_else(|| self.commit.clone())
    }
}

fn commit_of(entry: &Entry) -> Option<String> {
    let inputs = entry
        .input
        .values()
        .filter_map(|input| input.addon.as_ref());

    inputs.chain(&entry.addon).find_map(|addon| match addon {
        AddonSource::Git(git) => {
            let commit = git.rev.as_deref()?;

            Some(abbreviated_commit(commit).to_owned())
        }
        _ => None,
    })
}

fn version_of_source(source: &AddonSource) -> Option<String> {
    let version = source.version()?;

    match source {
        AddonSource::Modrinth(_) => (!looks_like_version_id(version)).then(|| version.to_owned()),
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

pub(crate) fn version_label(source: &AddonSource, entry: &Entry) -> Option<String> {
    let downloads = EntryDownloads::of(entry);

    downloads.version(Some(source)).or_else(|| {
        let file_name = downloads.file_names.first()?;
        FileName::read(file_name).version.map(str::to_owned)
    })
}
