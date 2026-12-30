use mcman_edit::entry_name;
use mcman_model::addons::{AddonKind, AddonSource};
use mcman_types::Side;

use mcman_model::project_kind::ProjectKind;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub source: AddonSource,
    pub slug: Option<String>,
    pub listed_title: Option<String>,
    pub curseforge_project_id: Option<u64>,
}

impl From<AddonSource> for Candidate {
    fn from(source: AddonSource) -> Self {
        Self {
            source,
            slug: None,
            listed_title: None,
            curseforge_project_id: None,
        }
    }
}

impl Candidate {
    pub fn install_folder(&self, kind: ProjectKind) -> &'static str {
        kind.install_folder(self.source.kind())
    }

    pub fn side(&self) -> Option<Side> {
        (self.source.kind() == AddonKind::PaperMc).then_some(Side::Server)
    }

    pub fn entry_name(&self) -> String {
        self.slug
            .clone()
            .unwrap_or_else(|| entry_name(&self.source))
    }

    pub fn title(&self) -> String {
        if let Some(title) = &self.listed_title {
            return title.clone();
        }

        match &self.source {
            AddonSource::GitHub(github) => github
                .repository
                .rsplit('/')
                .next()
                .unwrap_or(&github.repository)
                .to_owned(),
            AddonSource::Maven(maven) => maven.artifact.clone(),
            AddonSource::PaperMc(papermc) => papermc.project.clone(),
            AddonSource::Fabric(fabric) => format!("Fabric {}", fabric.install.name()),
            AddonSource::NeoForge(neoforge) => format!("NeoForge {}", neoforge.install.name()),
            AddonSource::Forge(forge) => format!("Forge {}", forge.install.name()),
            _ => self.entry_name(),
        }
    }
}
