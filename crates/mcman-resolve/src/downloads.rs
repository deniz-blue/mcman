use crate::file_name::FileName;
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
    pub files: Vec<DownloadAddon>,
    pub source_in_url: Option<AddonSource>,
    pub project_in_name: Option<String>,
    pub commit: Option<String>,
}

impl EntryDownloads {
    pub fn of(entry: &Entry) -> Self {
        let files: Vec<DownloadAddon> = entry.downloads().chain(entry.input_downloads()).collect();
        let main = files.first();
        let project_in_name = main
            .and_then(|download| download.path.file_name())
            .map(|name| FileName::read(name).project.to_owned());

        Self {
            source_in_url: main.and_then(|download| source_of_file_at(&download.url)),
            project_in_name,
            commit: commit_of(entry),
            files,
        }
    }

    pub fn main(&self) -> Option<&DownloadAddon> {
        self.files.first()
    }

    pub fn file_name(&self) -> Option<&str> {
        self.files
            .iter()
            .find_map(|download| download.path.file_name())
    }

    /// `version`, or else what the file name says.
    pub fn version_label(&self, declared: Option<&AddonSource>) -> Option<String> {
        self.version(declared).or_else(|| {
            let read = FileName::read(self.file_name()?);

            read.version.map(str::to_owned)
        })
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
