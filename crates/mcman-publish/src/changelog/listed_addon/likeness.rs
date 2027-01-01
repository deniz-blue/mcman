use mcman_model::{
    addons::{
        buildtools::BuildToolsAddon, download::DownloadAddon, modrinth::ModrinthAddon, AddonSource,
    },
    lockfile::File,
    target::DeclaredAs,
};

use crate::changelog::listed_addon::ListedAddon;

impl ListedAddon<'_> {
    pub fn is_same_addon_as(&self, other: &ListedAddon) -> bool {
        match (&self.entry.declared_as, &other.entry.declared_as) {
            (DeclaredAs::Package(ours), DeclaredAs::Package(theirs)) => ours.name == theirs.name,
            (DeclaredAs::Package(_), _) | (_, DeclaredAs::Package(_)) => false,
            _ => {
                let project = self.project();
                let is_told_apart_by_file = matches!(
                    project,
                    None | Some(AddonSource::GitHub(_) | AddonSource::Jenkins(_))
                );

                project == other.project()
                    && (!is_told_apart_by_file
                        || self.downloads.project_in_name == other.downloads.project_in_name)
            }
        }
    }

    pub fn has_same_version_as(&self, other: &ListedAddon) -> bool {
        self.downloads.commit == other.downloads.commit
            && self.build_tools_jar() == other.build_tools_jar()
            && self.files_it_comes_from().count() == other.files_it_comes_from().count()
            && self.files_it_comes_from().all(|file| {
                other
                    .files_it_comes_from()
                    .any(|held| file.is_same_file_as(held))
            })
    }

    pub fn shares_a_file_with(&self, other: &ListedAddon) -> bool {
        let is_in_the_other = |file: &DownloadAddon| {
            let mut held = other.downloads.files.iter();
            held.any(|held| held.is_same_file_as(file))
        };

        self.downloads.files.iter().any(is_in_the_other)
    }

    pub fn is_in_the_folder_of(&self, other: &ListedAddon) -> bool {
        self.folder() == other.folder()
    }

    pub fn shares_a_name_with(&self, other: &ListedAddon) -> bool {
        self.names()
            .any(|name| other.names().any(|held| name == held))
    }

    fn build_tools_jar(&self) -> Option<&BuildToolsAddon> {
        match self.entry.declared_addon()? {
            AddonSource::BuildTools(jar) => Some(jar),
            _ => None,
        }
    }

    fn files_it_comes_from(&self) -> impl Iterator<Item = &File> {
        let resolved = &self.entry.resolved;
        let not_local = resolved.input.values().filter(|input| {
            let source = input.addon.as_ref();
            source.is_none_or(AddonSource::is_pinned_by_lockfile)
        });
        let itself = resolved.input.is_empty().then_some(resolved);

        not_local.chain(itself).flat_map(|entry| &entry.output)
    }

    fn folder(&self) -> String {
        let inside = self.downloads.main().and_then(|main| main.path.parent());

        self.entry
            .directory
            .join(&inside.unwrap_or_default())
            .to_string()
    }

    fn names(&self) -> impl Iterator<Item = String> + '_ {
        [Some(&self.title), self.downloads.project_in_name.as_ref()]
            .into_iter()
            .flatten()
            .map(|name| {
                name.chars()
                    .filter(char::is_ascii_alphanumeric)
                    .map(|letter| letter.to_ascii_lowercase())
                    .collect()
            })
            .filter(|name: &String| !name.is_empty())
    }

    fn project(&self) -> Option<AddonSource> {
        let listed = self.entry.addon_of_output_file(0);
        let found = match listed {
            Some(AddonSource::Modrinth(_)) => &self
                .downloads
                .main()
                .and_then(|main| ModrinthAddon::of_file_url(&main.url))
                .map(AddonSource::Modrinth),
            Some(AddonSource::CurseForge(_)) => &None,
            _ => &self.downloads.source_in_url,
        };

        found
            .as_ref()
            .or(listed)
            .filter(|source| !matches!(source, AddonSource::Download(_)))
            .map(AddonSource::project_only)
    }
}
