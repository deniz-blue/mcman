use mcman_io::relative_path::RelativePath;
use mcman_model::{platform::Platform, project_kind::ProjectKind};

use crate::error::ProviderError;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FolderOnPlatforms {
    pub platforms: Vec<Platform>,
    pub folder: RelativePath,
}

impl FolderOnPlatforms {
    pub(crate) fn mod_or_plugin_folder(&self) -> Option<ProjectKind> {
        ProjectKind::mod_or_plugin_folder(&self.folder.to_string())
    }

    pub(crate) fn loaders_in_folder(&self) -> Result<Vec<String>, ProviderError> {
        let declared = Platform::loaders(&self.platforms);
        let fitting = ProjectKind::loaders_fitting_folder(&self.folder.to_string(), &declared);

        match self.mod_or_plugin_folder() {
            Some(kind) if fitting.is_empty() && !declared.is_empty() => {
                Err(ProviderError::NoPlatformForFolder {
                    folder: self.folder.to_string(),
                    kind: kind.name(),
                    needed: match kind {
                        ProjectKind::Plugin => "plugin server",
                        _ => "mod loader",
                    },
                })
            }
            _ => Ok(fitting),
        }
    }

    pub(crate) fn narrowed_by_folder(&self, loaders: &[String]) -> Option<ProjectKind> {
        let left_some_out =
            !loaders.is_empty() && loaders.len() < Platform::loaders(&self.platforms).len();

        self.mod_or_plugin_folder().filter(|_| left_some_out)
    }

    pub(crate) fn no_build(
        &self,
        kind: ProjectKind,
        name: &str,
        way_out: impl Into<String>,
    ) -> ProviderError {
        ProviderError::NoBuildForFolder {
            folder: self.folder.to_string().into(),
            kind: kind.name(),
            name: name.into(),
            way_out: way_out.into(),
        }
    }
}
