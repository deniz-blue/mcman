use std::path::{Path, PathBuf};

use mcman_edit::kdl::KdlPack;
use mcman_io::{fs::canonicalize_if_exists, relative_path::RelativePath};
use mcman_model::flat::FlatTarget;
use mcman_store::ObjectKey;
use mcman_types::Side;
use miette::{Result, SourceSpan};

use crate::{
    install::PathContent,
    package_cache::ObjectFile,
    project::{Project, LOOSE_FILES_FOLDERS},
    pull::{
        cache::ChangeCache,
        change::{NewUse, ProjectCopy},
        manifest::ManifestLayout,
        next_build::NextBuild,
    },
};

pub struct TargetInProject<'a> {
    pub project: &'a Project,
    pub flat: &'a FlatTarget,
    pub pack: KdlPack,
    pub layout: ManifestLayout,
}

impl TargetInProject<'_> {
    pub fn others_reached(&self, directory: &RelativePath, side: Option<Side>) -> Vec<String> {
        let target = &self.flat.target.name;
        let mut reached =
            self.layout
                .targets_getting(target, directory, side, self.flat.target.kind.side());
        reached.retain(|name| {
            self.project.flat.targets.iter().any(|flat| {
                flat.target.name == *name
                    && side.is_none_or(|side| side.overlaps(flat.target.kind.side()))
            })
        });

        self.in_manifest_order(&reached)
    }

    pub fn others_declaring(&self, line: SourceSpan) -> Vec<String> {
        self.project
            .flat
            .targets
            .iter()
            .filter(|other| other.target.name != self.flat.target.name)
            .filter(|other| {
                let scope = &other.scope;

                scope.addons().any(|(addon, _)| addon.span == line)
                    || scope.includes.iter().any(|include| include.span == line)
                    || scope.packages().any(|(package, _)| package.span == line)
            })
            .map(|other| other.target.name.clone())
            .collect()
    }

    pub fn also_reached(&self, next_build: &NextBuild, copy: &ProjectCopy) -> Vec<String> {
        let file = &copy.file.path;
        if !copy.is_declared {
            return self.others_reached(&file.parent().unwrap_or_default(), None);
        }

        next_build
            .entry_of(file)
            .or_else(|| next_build.folder_entry_over(file))
            .map(|entry| self.others_declaring(entry.written.span))
            .unwrap_or_default()
    }

    pub fn in_manifest_order(&self, names: &[String]) -> Vec<String> {
        self.project
            .flat
            .targets
            .iter()
            .map(|flat| &flat.target.name)
            .filter(|name| **name != self.flat.target.name && names.contains(name))
            .cloned()
            .collect()
    }

    pub fn is_used_by_a_non_pack_target(&self, names: &[String]) -> bool {
        self.project
            .flat
            .targets
            .iter()
            .any(|flat| !flat.target.kind.is_pack() && names.contains(&flat.target.name))
    }

    pub fn written_side(&self, added: &NewUse) -> Option<Side> {
        let given = self.layout.side_given_to(
            &self.pack,
            &self.flat.target.name,
            self.flat.target.kind.side(),
            added,
        );

        added.side.filter(|side| *side != given)
    }

    pub async fn unused_folder(&self, listed: &RelativePath) -> Result<Option<PathBuf>> {
        let base = self.loose_files_folder(&self.others_reached(listed, None));
        let own = self.own_files_folder();

        for base in [base, own.as_str()] {
            let folder = Path::new(base).join(listed);
            let there = canonicalize_if_exists(&self.project.directory().join(&folder)).await?;
            if there.is_none() {
                return Ok(Some(folder));
            }
        }

        Ok(None)
    }

    pub async fn copy_to(
        &self,
        cache: &ChangeCache,
        file: ObjectFile,
        to: PathBuf,
    ) -> Result<ProjectCopy> {
        let replaces = self.content_at(cache, &to).await?;

        Ok(ProjectCopy {
            file,
            to,
            is_declared: false,
            replaces,
        })
    }

    pub async fn copy_into_loose_files(
        &self,
        cache: &ChangeCache,
        file: ObjectFile,
    ) -> Result<ProjectCopy> {
        let directory = file.path.parent().unwrap_or_default();
        let base = self.loose_files_folder(&self.others_reached(&directory, None));
        let first = Path::new(base).join(&file.path);
        let own = Path::new(&self.own_files_folder()).join(&file.path);

        for to in [first.clone(), own] {
            let there = self.content_at(cache, &to).await?;
            if there.as_ref().is_none_or(|key| *key == file.object.key) {
                return Ok(ProjectCopy {
                    file,
                    to,
                    is_declared: false,
                    replaces: there,
                });
            }
        }

        self.copy_to(cache, file, first).await
    }

    fn own_files_folder(&self) -> String {
        format!("{}-files", self.flat.target.name)
    }

    fn loose_files_folder(&self, others: &[String]) -> &'static str {
        let mut sides = self
            .project
            .flat
            .targets
            .iter()
            .filter(|flat| {
                flat.target.name == self.flat.target.name || others.contains(&flat.target.name)
            })
            .map(|flat| flat.target.kind.side());
        let only = sides
            .next()
            .filter(|first| sides.all(|side| side == *first));
        let [any, client, server] = LOOSE_FILES_FOLDERS;

        match only {
            Some(Side::Client) => client,
            Some(Side::Server) => server,
            Some(Side::Both) | None => any,
        }
    }

    async fn content_at(&self, cache: &ChangeCache, path: &Path) -> Result<Option<ObjectKey>> {
        let path = self.project.directory().join(path);

        Ok(match cache.content(&path).await? {
            PathContent::File { key, .. } => Some(key),
            PathContent::Missing | PathContent::NotAFile => None,
        })
    }
}
