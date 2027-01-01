use crate::file_name::FileName;
use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{git::abbreviated_commit, AddonSource},
    package::{
        source::{
            curseforge::CurseForgeOrigin, download::Download, modrinth::ModrinthOrigin, PinnedInput,
        },
        ResolvedPackage,
    },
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

pub struct PackageDownloads<'a> {
    pub main: Option<&'a Download>,
    pub source_in_url: Option<AddonSource>,
    pub file_names: Vec<String>,
    pub project_in_name: Option<String>,
    pub commit: Option<String>,
}

impl<'a> PackageDownloads<'a> {
    pub fn of(packages: &'a [ResolvedPackage]) -> Self {
        let downloads: Vec<&Download> = packages
            .iter()
            .flat_map(ResolvedPackage::downloads)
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
            source_in_url: main.and_then(|download| source_of_file_at(&download.url)),
            file_names,
            project_in_name,
            commit: commit_of(packages),
        }
    }

    pub fn modrinth(&self) -> Option<&'a ModrinthOrigin> {
        self.main.and_then(|download| download.modrinth.as_ref())
    }

    pub fn curseforge(&self) -> Option<&'a CurseForgeOrigin> {
        self.main.and_then(|download| download.curseforge.as_ref())
    }

    pub fn folder_under(&self, directory: &RelativePath) -> RelativePath {
        match self.main {
            Some(download) => directory.join(&download.path.parent().unwrap_or_default()),
            None => directory.clone(),
        }
    }

    pub fn version(&self, declared: Option<&AddonSource>) -> Option<String> {
        declared
            .and_then(|declared| version_of_source(declared, self.main))
            .or_else(|| match &self.source_in_url {
                Some(AddonSource::Modrinth(_)) | None => None,
                Some(source) => source.version().map(str::to_owned),
            })
            .or_else(|| self.commit.clone())
    }
}

fn commit_of(packages: &[ResolvedPackage]) -> Option<String> {
    let mut inputs = packages.iter().flat_map(|package| &package.inputs);

    inputs.find_map(|input| match input {
        PinnedInput::Git(git) => Some(abbreviated_commit(&git.commit).to_owned()),
        _ => None,
    })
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

pub(crate) fn version_label(source: &AddonSource, packages: &[ResolvedPackage]) -> Option<String> {
    packages.first()?;
    let downloads = PackageDownloads::of(packages);

    downloads.version(Some(source)).or_else(|| {
        let file_name = downloads.file_names.first()?;
        FileName::read(file_name).version.map(str::to_owned)
    })
}
