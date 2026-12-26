use std::path::Path;

use async_trait::async_trait;
use mcman_model::addons::{
    buildtools::BuildToolsAddon, download::DownloadAddon, fabric::FabricLoaderAddon,
    file::FileAddon, folder::FolderAddon, forge::ForgeServerAddon, git::GitAddon,
    jenkins::JenkinsAddon, maven::MavenAddon, neoforge::NeoForgeServerAddon, papermc::PaperMcAddon,
    version_request::VersionRequest,
};
use miette::Result;
use url::Url;

use crate::{
    context::AppContext,
    editing::describe::{AddonInfo, AddonVersionInfo, DescribeAddon},
};

const COMMIT_LENGTH: usize = 40;
const SHORT_COMMIT_LENGTH: usize = 7;

struct TitleFromTheLine {
    title: String,
    page: Option<Url>,
}

impl AddonInfo for TitleFromTheLine {
    fn title(&self) -> String {
        self.title.clone()
    }

    fn page(&self) -> Option<Url> {
        self.page.clone()
    }
}

struct VersionFromTheLine {
    name: String,
    page: Option<Url>,
}

impl AddonVersionInfo for VersionFromTheLine {
    fn name(&self) -> String {
        self.name.clone()
    }

    fn page(&self) -> Option<Url> {
        self.page.clone()
    }
}

fn titled(title: impl Into<String>, page: Option<Url>) -> Result<Box<dyn AddonInfo>> {
    Ok(Box::new(TitleFromTheLine {
        title: title.into(),
        page,
    }))
}

fn on_version(
    name: Option<String>,
    page: Option<Url>,
) -> Result<Option<Box<dyn AddonVersionInfo>>> {
    Ok(name.map(|name| Box::new(VersionFromTheLine { name, page }) as Box<dyn AddonVersionInfo>))
}

fn exact(written: &Option<String>) -> Option<&str> {
    VersionRequest::of(written.as_deref()).exact()
}

fn capitalised(word: &str) -> String {
    let mut letters = word.chars();

    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

fn server_version(version: &Option<String>, build: &Option<String>) -> Option<String> {
    let build = exact(build).map(|build| format!("#{build}"));
    let parts: Vec<String> = [exact(version).map(str::to_owned), build]
        .into_iter()
        .flatten()
        .collect();

    Some(parts.join(" ")).filter(|name| !name.is_empty())
}

fn path_text(path: &Path) -> String {
    path_clean::clean(path).display().to_string()
}

fn maven_page(addon: &MavenAddon, version: Option<&str>) -> Option<Url> {
    let is_named = !addon.group.is_empty() && !addon.artifact.is_empty();
    if addon.repository.is_some() || !is_named {
        return None;
    }
    let artifact = format!(
        "https://central.sonatype.com/artifact/{}/{}",
        addon.group, addon.artifact
    );
    let address = match version {
        Some(version) => format!("{artifact}/{version}"),
        None => artifact,
    };

    Url::parse(&address).ok()
}

#[async_trait]
impl DescribeAddon for MavenAddon {
    async fn info(&self, _ctx: &AppContext) -> Result<Box<dyn AddonInfo>> {
        let title = format!("{}:{}", self.group, self.artifact);

        titled(title, self.offline_page())
    }

    async fn version_info(&self, _ctx: &AppContext) -> Result<Option<Box<dyn AddonVersionInfo>>> {
        let version = exact(&self.version).map(str::to_owned);

        on_version(version, self.offline_version_page())
    }

    fn offline_page(&self) -> Option<Url> {
        maven_page(self, None)
    }

    fn offline_version_page(&self) -> Option<Url> {
        maven_page(self, Some(exact(&self.version)?))
    }
}

#[async_trait]
impl DescribeAddon for PaperMcAddon {
    async fn info(&self, _ctx: &AppContext) -> Result<Box<dyn AddonInfo>> {
        titled(capitalised(&self.project), None)
    }

    async fn version_info(&self, _ctx: &AppContext) -> Result<Option<Box<dyn AddonVersionInfo>>> {
        on_version(server_version(&self.version, &self.build), None)
    }
}

#[async_trait]
impl DescribeAddon for BuildToolsAddon {
    async fn info(&self, _ctx: &AppContext) -> Result<Box<dyn AddonInfo>> {
        titled(self.software.title(), None)
    }

    async fn version_info(&self, _ctx: &AppContext) -> Result<Option<Box<dyn AddonVersionInfo>>> {
        on_version(server_version(&self.version, &self.build), None)
    }
}

#[async_trait]
impl DescribeAddon for FabricLoaderAddon {
    async fn info(&self, _ctx: &AppContext) -> Result<Box<dyn AddonInfo>> {
        titled("Fabric", None)
    }

    async fn version_info(&self, _ctx: &AppContext) -> Result<Option<Box<dyn AddonVersionInfo>>> {
        on_version(exact(&self.loader).map(str::to_owned), None)
    }
}

#[async_trait]
impl DescribeAddon for NeoForgeServerAddon {
    async fn info(&self, _ctx: &AppContext) -> Result<Box<dyn AddonInfo>> {
        titled("NeoForge", None)
    }

    async fn version_info(&self, _ctx: &AppContext) -> Result<Option<Box<dyn AddonVersionInfo>>> {
        on_version(exact(&self.version).map(str::to_owned), None)
    }
}

#[async_trait]
impl DescribeAddon for ForgeServerAddon {
    async fn info(&self, _ctx: &AppContext) -> Result<Box<dyn AddonInfo>> {
        titled("Forge", None)
    }

    async fn version_info(&self, _ctx: &AppContext) -> Result<Option<Box<dyn AddonVersionInfo>>> {
        on_version(exact(&self.version).map(str::to_owned), None)
    }
}

fn job_page(addon: &JenkinsAddon, build: Option<&str>) -> Option<Url> {
    if addon.job.is_empty() {
        return None;
    }
    let folders: String = addon
        .job
        .split('/')
        .map(|part| format!("job/{part}/"))
        .collect();
    let job = format!("{}/{folders}", addon.url.trim_end_matches('/'));
    let address = match build {
        Some(build) => format!("{job}{build}/"),
        None => job,
    };

    Url::parse(&address).ok()
}

#[async_trait]
impl DescribeAddon for JenkinsAddon {
    async fn info(&self, _ctx: &AppContext) -> Result<Box<dyn AddonInfo>> {
        titled(&self.job, self.offline_page())
    }

    async fn version_info(&self, _ctx: &AppContext) -> Result<Option<Box<dyn AddonVersionInfo>>> {
        let build = exact(&self.build).map(|build| format!("#{build}"));

        on_version(build, self.offline_version_page())
    }

    fn offline_page(&self) -> Option<Url> {
        job_page(self, None)
    }

    fn offline_version_page(&self) -> Option<Url> {
        job_page(self, Some(exact(&self.build)?))
    }
}

fn repository_name(url: &str) -> &str {
    let trimmed = url.trim_end_matches('/');
    let last = trimmed.rsplit(['/', ':']).next().unwrap_or(trimmed);

    last.strip_suffix(".git").unwrap_or(last)
}

fn shortened(rev: &str) -> &str {
    let is_commit = rev.len() == COMMIT_LENGTH && rev.bytes().all(|byte| byte.is_ascii_hexdigit());

    match is_commit {
        true => &rev[..SHORT_COMMIT_LENGTH],
        false => rev,
    }
}

#[async_trait]
impl DescribeAddon for GitAddon {
    async fn info(&self, _ctx: &AppContext) -> Result<Box<dyn AddonInfo>> {
        titled(repository_name(&self.url), self.offline_page())
    }

    async fn version_info(&self, _ctx: &AppContext) -> Result<Option<Box<dyn AddonVersionInfo>>> {
        let rev = self.rev.as_deref().map(shortened).map(str::to_owned);

        on_version(rev, None)
    }

    fn offline_page(&self) -> Option<Url> {
        Url::parse(&self.url)
            .ok()
            .filter(|url| matches!(url.scheme(), "http" | "https"))
    }
}

#[async_trait]
impl DescribeAddon for DownloadAddon {
    async fn info(&self, _ctx: &AppContext) -> Result<Box<dyn AddonInfo>> {
        let name = DownloadAddon::file_name_of(&self.url);
        let title = name.map_or_else(|| self.url.clone(), |name| name.to_string());

        titled(title, None)
    }

    async fn version_info(&self, _ctx: &AppContext) -> Result<Option<Box<dyn AddonVersionInfo>>> {
        Ok(None)
    }
}

#[async_trait]
impl DescribeAddon for FileAddon {
    async fn info(&self, _ctx: &AppContext) -> Result<Box<dyn AddonInfo>> {
        titled(path_text(&self.from), None)
    }

    async fn version_info(&self, _ctx: &AppContext) -> Result<Option<Box<dyn AddonVersionInfo>>> {
        Ok(None)
    }
}

#[async_trait]
impl DescribeAddon for FolderAddon {
    async fn info(&self, _ctx: &AppContext) -> Result<Box<dyn AddonInfo>> {
        titled(path_text(&self.from), None)
    }

    async fn version_info(&self, _ctx: &AppContext) -> Result<Option<Box<dyn AddonVersionInfo>>> {
        Ok(None)
    }
}
