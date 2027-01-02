use std::path::Path;

use async_trait::async_trait;
use mcman_edit::ProjectVersion;
use mcman_model::addons::{
    buildtools::BuildToolsAddon,
    download::DownloadAddon,
    fabric::FabricAddon,
    file::FileAddon,
    folder::FolderAddon,
    forge::ForgeAddon,
    git::{abbreviated_commit, GitAddon},
    jenkins::JenkinsAddon,
    maven::MavenAddon,
    neoforge::NeoForgeAddon,
    papermc::PaperMcAddon,
};
use mcman_model::version::exact_version;
use miette::Result;
use url::Url;

use crate::{
    describe::DescribeAddon,
    providers::{PublishedProject, PublishedRelease},
};
use mcman_resolve::context::AppContext;

fn titled(title: impl Into<String>, page: Option<Url>) -> Result<PublishedProject> {
    Ok(PublishedProject {
        title: title.into(),
        page,
        ..PublishedProject::default()
    })
}

fn on_version(name: Option<String>, page: Option<Url>) -> Result<Option<PublishedRelease>> {
    Ok(name.map(|name| PublishedRelease {
        version: ProjectVersion {
            number: name,
            ..ProjectVersion::default()
        },
        page,
        ..PublishedRelease::default()
    }))
}

fn server_version(version: &Option<String>, build: &Option<String>) -> Option<String> {
    let build = exact_version(build.as_deref()).map(|build| format!("#{build}"));
    let parts: Vec<String> = [exact_version(version.as_deref()).map(str::to_owned), build]
        .into_iter()
        .flatten()
        .collect();

    Some(parts.join(" ")).filter(|name| !name.is_empty())
}

fn path_text(path: &Path) -> String {
    path_clean::clean(path).display().to_string()
}

#[async_trait]
impl DescribeAddon for MavenAddon {
    async fn info(&self, _ctx: &AppContext) -> Result<PublishedProject> {
        let title = format!("{}:{}", self.group, self.artifact);

        titled(title, self.page())
    }

    async fn version_info(&self, _ctx: &AppContext) -> Result<Option<PublishedRelease>> {
        let version = exact_version(self.version.as_deref()).map(str::to_owned);

        on_version(version, self.version_page())
    }
}

#[async_trait]
impl DescribeAddon for PaperMcAddon {
    async fn info(&self, _ctx: &AppContext) -> Result<PublishedProject> {
        titled(self.title(), None)
    }

    async fn version_info(&self, _ctx: &AppContext) -> Result<Option<PublishedRelease>> {
        on_version(server_version(&self.version, &self.build), None)
    }
}

#[async_trait]
impl DescribeAddon for BuildToolsAddon {
    async fn info(&self, _ctx: &AppContext) -> Result<PublishedProject> {
        titled(self.software.title(), None)
    }

    async fn version_info(&self, _ctx: &AppContext) -> Result<Option<PublishedRelease>> {
        on_version(server_version(&self.version, &self.build), None)
    }
}

#[async_trait]
impl DescribeAddon for FabricAddon {
    async fn info(&self, _ctx: &AppContext) -> Result<PublishedProject> {
        titled("Fabric", None)
    }

    async fn version_info(&self, _ctx: &AppContext) -> Result<Option<PublishedRelease>> {
        on_version(
            exact_version(self.loader.as_deref()).map(str::to_owned),
            None,
        )
    }
}

#[async_trait]
impl DescribeAddon for NeoForgeAddon {
    async fn info(&self, _ctx: &AppContext) -> Result<PublishedProject> {
        titled("NeoForge", None)
    }

    async fn version_info(&self, _ctx: &AppContext) -> Result<Option<PublishedRelease>> {
        on_version(
            exact_version(self.version.as_deref()).map(str::to_owned),
            None,
        )
    }
}

#[async_trait]
impl DescribeAddon for ForgeAddon {
    async fn info(&self, _ctx: &AppContext) -> Result<PublishedProject> {
        titled("Forge", None)
    }

    async fn version_info(&self, _ctx: &AppContext) -> Result<Option<PublishedRelease>> {
        on_version(
            exact_version(self.version.as_deref()).map(str::to_owned),
            None,
        )
    }
}

#[async_trait]
impl DescribeAddon for JenkinsAddon {
    async fn info(&self, _ctx: &AppContext) -> Result<PublishedProject> {
        titled(&self.job, self.page())
    }

    async fn version_info(&self, _ctx: &AppContext) -> Result<Option<PublishedRelease>> {
        let build = exact_version(self.build.as_deref()).map(|build| format!("#{build}"));

        on_version(build, self.version_page())
    }
}

#[async_trait]
impl DescribeAddon for GitAddon {
    async fn info(&self, _ctx: &AppContext) -> Result<PublishedProject> {
        titled(self.repository_name(), self.page())
    }

    async fn version_info(&self, _ctx: &AppContext) -> Result<Option<PublishedRelease>> {
        let rev = self
            .rev
            .as_deref()
            .map(abbreviated_commit)
            .map(str::to_owned);

        on_version(rev, None)
    }
}

#[async_trait]
impl DescribeAddon for DownloadAddon {
    async fn info(&self, _ctx: &AppContext) -> Result<PublishedProject> {
        let name = DownloadAddon::file_name_of(&self.url);
        let title = name.map_or_else(|| self.url.clone(), |name| name.to_string());

        titled(title, None)
    }

    async fn version_info(&self, _ctx: &AppContext) -> Result<Option<PublishedRelease>> {
        Ok(None)
    }
}

#[async_trait]
impl DescribeAddon for FileAddon {
    async fn info(&self, _ctx: &AppContext) -> Result<PublishedProject> {
        titled(path_text(&self.from), None)
    }

    async fn version_info(&self, _ctx: &AppContext) -> Result<Option<PublishedRelease>> {
        Ok(None)
    }
}

#[async_trait]
impl DescribeAddon for FolderAddon {
    async fn info(&self, _ctx: &AppContext) -> Result<PublishedProject> {
        titled(path_text(&self.from), None)
    }

    async fn version_info(&self, _ctx: &AppContext) -> Result<Option<PublishedRelease>> {
        Ok(None)
    }
}
