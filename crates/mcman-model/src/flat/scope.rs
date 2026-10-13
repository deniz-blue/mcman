use mcman_io::relative_path::RelativePath;
use mcman_kdl::Spanned;

use crate::{
    addons::Addon,
    flat::FlattenError,
    manifest::{Directory, Group, Include, PackageDeclaration, TargetMeta},
    platform::{Platform, Side},
};

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Scope {
    pub platforms: Vec<Spanned<Platform>>,
    pub includes: Vec<Spanned<Include>>,
    pub directories: Vec<Directory>,
    pub meta: TargetMeta,
}

impl Scope {
    pub fn addons(&self) -> impl Iterator<Item = (&Spanned<Addon>, &RelativePath)> {
        self.directories.iter().flat_map(|directory| {
            directory
                .addons
                .iter()
                .map(|addon| (addon, &directory.path))
        })
    }

    pub fn packages(&self) -> impl Iterator<Item = (&Spanned<PackageDeclaration>, &RelativePath)> {
        self.directories.iter().flat_map(|directory| {
            directory
                .packages
                .iter()
                .map(|package| (package, &directory.path))
        })
    }

    pub(super) fn installed_on(&self, target_side: Option<Side>) -> Scope {
        let mut scope = self.clone();

        for directory in &mut scope.directories {
            directory.retain_installed_on(target_side);
        }
        scope.directories.retain(|directory| !directory.is_empty());

        scope
    }

    pub(super) fn extend(&mut self, group: &Group) -> Result<(), FlattenError> {
        for platform in &group.platforms {
            self.add_platform(platform, group)?;
        }

        self.includes.extend(group.includes.iter().cloned());
        self.meta.extend(&group.meta);

        for directory in &group.directories {
            self.merge_directory(directory, group)?;
        }

        Ok(())
    }

    pub(super) fn check_required_platforms(&self) -> Result<(), FlattenError> {
        for platform in &self.platforms {
            for required in platform.requires() {
                let declared = self
                    .platforms
                    .iter()
                    .any(|candidate| candidate.type_name() == *required);

                if !declared {
                    return Err(FlattenError::MissingPlatform {
                        name: platform.type_name().to_owned(),
                        required: (*required).to_owned(),
                        at: platform.span,
                    });
                }
            }
        }

        Ok(())
    }

    fn add_platform(
        &mut self,
        platform: &Spanned<Platform>,
        group: &Group,
    ) -> Result<(), FlattenError> {
        let same_type = self
            .platforms
            .iter()
            .find(|declared| declared.type_name() == platform.type_name());

        if let Some(first) = same_type {
            return Err(FlattenError::RedeclaredPlatform {
                name: platform.type_name().to_owned(),
                group: group.label.clone(),
                at: platform.span,
                first: first.span,
            });
        }

        self.platforms.push(platform.clone());
        Ok(())
    }

    fn merge_directory(
        &mut self,
        directory: &Directory,
        group: &Group,
    ) -> Result<(), FlattenError> {
        let merged = self.directory(&directory.path);

        for package in &directory.packages {
            if merged
                .packages
                .iter()
                .any(|declared| declared.name == package.name)
            {
                return Err(FlattenError::RedeclaredPackage {
                    name: package.name.clone(),
                    group: group.label.clone(),
                    at: package.span,
                });
            }

            merged.packages.push(package.clone());
        }

        merged.addons.extend(directory.addons.iter().cloned());

        Ok(())
    }

    fn directory(&mut self, path: &RelativePath) -> &mut Directory {
        match self
            .directories
            .iter()
            .position(|directory| directory.path == *path)
        {
            Some(index) => &mut self.directories[index],
            None => {
                self.directories.push(Directory {
                    path: path.clone(),
                    ..Directory::default()
                });
                self.directories.last_mut().expect("just pushed")
            }
        }
    }
}
