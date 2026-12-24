use mcman_model::{
    manifest::{Group, Manifest},
    platform::{minecraft::MinecraftPlatform, Platform},
};
use mcman_ops::{editing::ProjectKind, resolve::addon::modrinth::loaders_for};

pub struct Surroundings {
    platforms: Vec<Platform>,
    folder: String,
}

impl Surroundings {
    pub fn of(manifest: &Manifest, offset: usize) -> Self {
        let mut platforms = Vec::new();
        let mut folders = Vec::new();
        let mut group = Some(&manifest.root);

        while let Some(here) = group {
            platforms.extend(here.platforms.iter().map(|found| found.value.clone()));
            folders.extend(
                here.directories
                    .iter()
                    .filter(|directory| holds(directory.span, offset)),
            );
            group = here
                .subgroups
                .iter()
                .find(|subgroup| holds(subgroup.span, offset))
                .map(|subgroup| &subgroup.value);
        }

        if MinecraftPlatform::version_in(&platforms).is_none() {
            platforms.extend(declared_below(&manifest.root));
        }

        let folder = folders
            .iter()
            .min_by_key(|directory| directory.span.len())
            .map_or_else(String::new, |directory| directory.path.to_string());

        Self { platforms, folder }
    }

    pub fn minecraft(&self) -> Option<&str> {
        MinecraftPlatform::version_in(&self.platforms)
    }

    pub fn project_kind(&self) -> ProjectKind {
        ProjectKind::in_folder(&self.folder, &loaders_for(&self.platforms))
    }

    pub fn platform_loaders(&self) -> Vec<String> {
        loaders_for(&self.platforms)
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

fn declared_below(group: &Group) -> Vec<Platform> {
    group
        .subgroups
        .iter()
        .flat_map(|subgroup| {
            let own = subgroup.platforms.iter().map(|found| found.value.clone());

            own.chain(declared_below(&subgroup.value))
        })
        .collect()
}
