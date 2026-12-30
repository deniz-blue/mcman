use mcman_model::project_kind::ProjectKind;
use mcman_model::{manifest::Manifest, platform::Platform};

pub struct Surroundings {
    pub platforms: Vec<Platform>,
    folder: String,
}

impl Surroundings {
    pub fn of(manifest: &Manifest, offset: usize) -> Self {
        let mut platforms = Vec::new();
        let mut folders = Vec::new();
        let mut here = &manifest.root;

        loop {
            folders.extend(
                here.directories
                    .iter()
                    .filter(|directory| holds(directory.span, offset)),
            );
            let inner = here
                .subgroups
                .iter()
                .find(|subgroup| holds(subgroup.span, offset));
            let Some(inner) = inner else {
                break;
            };
            platforms.extend(here.platforms.iter().map(|found| found.value.clone()));
            here = &inner.value;
        }
        platforms.extend(here.platforms_below());

        let folder = folders
            .iter()
            .min_by_key(|directory| directory.span.len())
            .map_or_else(String::new, |directory| directory.path.to_string());

        Self { platforms, folder }
    }

    pub fn minecraft(&self) -> Option<&str> {
        Platform::minecraft_version(&self.platforms)
    }

    pub fn project_kind(&self) -> ProjectKind {
        ProjectKind::in_folder(&self.folder, &Platform::loaders(&self.platforms))
    }

    pub fn platform_loaders(&self) -> Vec<String> {
        Platform::loaders(&self.platforms)
    }

    pub fn loaders(&self, chosen: Option<&str>) -> Vec<String> {
        match chosen {
            Some(loader) => vec![loader.to_owned()],
            None => ProjectKind::loaders_for_folder(&self.folder, &self.platform_loaders()),
        }
    }
}

fn holds(span: miette::SourceSpan, offset: usize) -> bool {
    (span.offset()..span.offset() + span.len()).contains(&offset)
}
