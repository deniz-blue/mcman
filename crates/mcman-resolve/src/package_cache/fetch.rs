use std::path::PathBuf;

use mcman_io::{
    fs::{is_executable, metadata},
    location::Location,
};
use mcman_model::{
    addons::{install::InstallKind, AddonSource},
    lockfile::File,
    manifest::Include,
    target::{DeclaredAs, TargetEntry},
};
use mcman_output::TaskHandle;
use miette::{miette, IntoDiagnostic, Result};

use crate::{
    context::AppContext,
    include::{check_file_beside_pack, on_disk::pack_on_disk},
    package_cache::{
        download::{download_object, find_or_copy_into_store, is_a_zip},
        extract::extract_files,
        object_file::ObjectFile,
    },
};

pub(super) struct EntryFetch<'a> {
    pub ctx: &'a AppContext,
    pub manifest: &'a Location,
    pub entry: &'a TargetEntry,
    pub parent: &'a TaskHandle,
}

struct Pack {
    location: Location,
    file: File,
}

impl EntryFetch<'_> {
    pub async fn outputs(&self, task: impl FnOnce() -> TaskHandle) -> Result<Vec<ObjectFile>> {
        let output = &self.entry.resolved.output;
        if let DeclaredAs::Include(include) = &self.entry.declared_as {
            if !output.is_empty() && output.iter().all(|file| file.url.is_none()) {
                let pack = self.pack_of(include).await?;
                let location = self.manifest.join(&pack.location.to_string())?;
                let checksums = pack.file.checksums.as_ref();
                let stored = find_or_copy_into_store(self.ctx, &location, checksums).await?;

                if is_a_zip(self.ctx, &stored.key)? {
                    return extract_files(self.ctx, location, checksums, output, task()).await;
                }
            }
        }

        let mut files = Vec::with_capacity(output.len());
        for file in output {
            files.push(self.output(file).await?);
        }

        Ok(files)
    }

    async fn output(&self, file: &File) -> Result<ObjectFile> {
        match &self.entry.declared_as {
            DeclaredAs::Use => {
                self.file_of_addon(self.entry.resolved.addon.as_ref(), file)
                    .await
            }
            DeclaredAs::Package(_) => self.of_inputs(file).await,
            DeclaredAs::Include(include) => match file.url {
                Some(_) => self.download(file).await,
                None => self.beside(include, file).await,
            },
        }
    }

    pub async fn file_of_addon(
        &self,
        addon: Option<&AddonSource>,
        file: &File,
    ) -> Result<ObjectFile> {
        match addon {
            Some(AddonSource::File(addon)) => self.local(addon.from.clone(), file).await,
            Some(AddonSource::Folder(addon)) => {
                let from = addon.from.join(file.source().as_path());

                self.local(from, file).await
            }
            Some(AddonSource::Fabric(addon))
                if addon.install == InstallKind::Client && file.url.is_none() =>
            {
                self.fabric_profile(addon.loader.as_deref(), file).await
            }
            _ => self.download(file).await,
        }
    }

    async fn of_inputs(&self, file: &File) -> Result<ObjectFile> {
        let found = self.entry.resolved.input.values().find_map(|input| {
            let held = input
                .output
                .iter()
                .find(|held| input.directory.join(&held.path) == *file.source())?;

            Some((input.addon.as_ref(), held))
        });
        let (addon, held) = found.ok_or_else(|| {
            miette!(
                "`{}` has no input file `{}`",
                self.entry.label,
                file.source()
            )
        })?;
        let object = self.file_of_addon(addon, held).await?;

        Ok(ObjectFile {
            path: file.path.clone(),
            ..object
        })
    }

    async fn download(&self, file: &File) -> Result<ObjectFile> {
        let download = file
            .download()
            .ok_or_else(|| miette!("`{}` has no url to get it from", file.path))?;

        Ok(ObjectFile {
            path: file.path.clone(),
            object: download_object(self.ctx, &download, self.parent).await?,
            executable: false,
        })
    }

    async fn local(&self, from: PathBuf, file: &File) -> Result<ObjectFile> {
        let location = self.manifest.join(&from.to_string_lossy())?;
        let executable = match &location {
            Location::Path(path) => is_executable(&metadata(path).await?),
            Location::Url(_) => false,
        };
        let checksums = file.checksums.as_ref();

        Ok(ObjectFile {
            path: file.path.clone(),
            object: find_or_copy_into_store(self.ctx, &location, checksums).await?,
            executable,
        })
    }

    async fn fabric_profile(&self, loader: Option<&str>, file: &File) -> Result<ObjectFile> {
        let (Some(minecraft), Some(loader)) = (&self.entry.minecraft, loader) else {
            return Err(miette!(
                "`{}` needs a Minecraft and a loader version",
                file.path
            ));
        };
        let text = self.ctx.fabric_profile_text(minecraft, loader).await?;
        let object = self.ctx.store.objects().put_bytes(text.as_bytes()).await;

        Ok(ObjectFile {
            path: file.path.clone(),
            object: object.into_diagnostic()?,
            executable: false,
        })
    }

    async fn beside(&self, include: &Include, file: &File) -> Result<ObjectFile> {
        let pack = self.pack_of(include).await?;
        let pack_file = self.manifest.join(&pack.location.to_string())?;
        let location = check_file_beside_pack(&include.source, &pack_file, file.source())?;
        let checksums = file.checksums.as_ref();

        Ok(ObjectFile {
            path: file.path.clone(),
            object: find_or_copy_into_store(self.ctx, &location, checksums).await?,
            executable: false,
        })
    }

    async fn pack_of(&self, include: &Include) -> Result<Pack> {
        let missing = || miette!("`{}` has no pack file locked", self.entry.label);
        let mut inputs = self.entry.resolved.input.values();
        let input = inputs
            .find(|input| !input.output.is_empty())
            .ok_or_else(missing)?;
        let file = input.output.first().ok_or_else(missing)?.clone();
        let exact = input.addon.as_ref().unwrap_or(&include.source);
        let on_disk = pack_on_disk(self.ctx, self.manifest, include, exact).await?;
        let location = match on_disk {
            Some(location) => location,
            None => Location::from(file.url.clone().ok_or_else(missing)?),
        };

        Ok(Pack { location, file })
    }
}
