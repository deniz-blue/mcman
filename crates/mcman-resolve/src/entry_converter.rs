use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{Addon, AddonMeta},
    lockfile::{Entry, File},
    manifest::{EntryNodeKind, Include, Package},
    platform::Platform,
    target::{DeclaredAs, TargetEntry},
};
use mcman_types::Side;

use crate::{error::ProviderError, include::exclude::Exclusion, locking::LockKey};

pub struct EntryConverter<'a> {
    pub platforms: &'a [Platform],
    pub side: Side,
}

impl EntryConverter<'_> {
    pub fn target_entry_of_use(
        &self,
        addon: &Addon,
        directory: &RelativePath,
        mut resolved: Entry,
    ) -> TargetEntry {
        resolved.addon.get_or_insert_with(|| addon.source.clone());

        TargetEntry {
            declared_as: DeclaredAs::Use,
            label: addon.source.line(),
            directory: directory.clone(),
            meta: addon.meta.clone(),
            minecraft: self.minecraft(),
            resolved,
        }
    }

    pub fn target_entry_of_package(
        &self,
        package: &Package,
        directory: &RelativePath,
        resolved: Entry,
    ) -> TargetEntry {
        TargetEntry {
            declared_as: DeclaredAs::Package(package.clone()),
            label: EntryNodeKind::Package.label(&package.name),
            directory: directory.clone(),
            meta: package.meta.clone(),
            minecraft: self.minecraft(),
            resolved,
        }
    }

    pub fn target_entries_of_include(
        &self,
        include: &Include,
        locked: &Entry,
    ) -> Result<Vec<TargetEntry>, ProviderError> {
        let mut exclusion = Exclusion::of(&include.pack().excludes, locked)?;
        let kept: Vec<&File> = locked
            .output
            .iter()
            .filter(|file| !exclusion.leaves_out(file))
            .collect();
        exclusion.check_each_matched()?;

        let downloads = kept.iter().filter(|file| file.url.is_some()).map(|file| {
            let resolved = Entry {
                output: vec![unmarked(file)],
                ..Entry::default()
            };

            self.target_entry_of_pack(include, file.meta_or_default(), resolved)
        });
        let mut entries: Vec<TargetEntry> = downloads.collect();
        self.refuse_what_cannot_be_downloaded(&kept)?;

        let mut pack = locked.input.clone();
        pack.retain(|_, input| !input.output.is_empty());
        for side in [Side::Both, Side::Client, Side::Server] {
            let files: Vec<File> = kept
                .iter()
                .filter(|file| file.url.is_none() && file.addon.is_none())
                .filter(|file| file.meta_or_default().side() == side)
                .map(|file| unmarked(file))
                .collect();
            if files.is_empty() {
                continue;
            }
            let meta = AddonMeta {
                side: side.narrowed(),
                ..AddonMeta::default()
            };
            let resolved = Entry {
                input: pack.clone(),
                output: files,
                ..Entry::default()
            };
            entries.push(self.target_entry_of_pack(include, meta, resolved));
        }

        Ok(entries)
    }

    pub fn lockfile_entry_of_use(&self, addon: &Addon, resolved: &Entry) -> Entry {
        let written = addon.source.line();
        let mut entry = resolved.clone();
        entry.addon = entry.addon.filter(|exact| exact.line() != written);

        entry
    }

    pub fn lockfile_entry_of_include(&self, include: &Include, resolved: &Entry) -> Entry {
        let excluded: Vec<String> = include
            .pack()
            .excludes
            .iter()
            .map(|exclude| exclude.lock_key(&[]))
            .collect();
        let mut entry = resolved.clone();
        entry
            .input
            .retain(|key, input| !input.output.is_empty() || excluded.contains(key));

        entry
    }

    pub fn lockfile_entry_of_package(&self, package: &Package, resolved: &Entry) -> Entry {
        let input = package
            .inputs
            .iter()
            .filter(|input| input.value.source.is_pinned_by_lockfile())
            .filter_map(|input| {
                let key = input.value.lock_key(self.platforms);
                let written = input.value.source.line();
                let mut held = resolved.input.get(&key)?.clone();
                held.addon = held.addon.filter(|exact| exact.line() != written);

                Some((key, held))
            })
            .collect();
        let output = resolved
            .output
            .iter()
            .map(|file| File::copied(file.source().clone(), file.path.clone()))
            .collect();

        Entry {
            input,
            output,
            ..Entry::default()
        }
    }

    fn target_entry_of_pack(
        &self,
        include: &Include,
        meta: AddonMeta,
        resolved: Entry,
    ) -> TargetEntry {
        TargetEntry {
            declared_as: DeclaredAs::Include(include.clone()),
            label: include.label(),
            directory: RelativePath::root(),
            meta,
            minecraft: self.minecraft(),
            resolved,
        }
    }

    fn refuse_what_cannot_be_downloaded(&self, files: &[&File]) -> Result<(), ProviderError> {
        let refused = files.iter().find(|file| {
            file.url.is_none()
                && file.addon.is_some()
                && file.meta_or_default().installs_on(self.side)
        });

        match refused {
            Some(file) => Err(ProviderError::CurseForgeDownloadNotAllowed {
                name: file.path.file_name().unwrap_or_default().to_owned(),
            }),
            None => Ok(()),
        }
    }

    fn minecraft(&self) -> Option<String> {
        Platform::minecraft_version(self.platforms).map(str::to_owned)
    }
}

fn unmarked(file: &File) -> File {
    File {
        meta: None,
        ..file.clone()
    }
}
