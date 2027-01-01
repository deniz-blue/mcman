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

/// Turns what is locked for a manifest entry into its share of one target, and back into what
/// the lockfile keeps.
pub struct Placement<'a> {
    pub platforms: &'a [Platform],
    pub side: Side,
}

impl Placement<'_> {
    pub fn used(
        &self,
        addon: &Addon,
        directory: &RelativePath,
        mut contents: Entry,
    ) -> TargetEntry {
        contents.addon.get_or_insert_with(|| addon.source.clone());

        TargetEntry {
            declared_as: DeclaredAs::Use,
            label: addon.source.line(),
            directory: directory.clone(),
            meta: addon.meta.clone(),
            minecraft: self.minecraft(),
            contents,
        }
    }

    pub fn packaged(
        &self,
        package: &Package,
        directory: &RelativePath,
        contents: Entry,
    ) -> TargetEntry {
        TargetEntry {
            declared_as: DeclaredAs::Package(package.clone()),
            label: EntryNodeKind::Package.label(&package.name),
            directory: directory.clone(),
            meta: package.meta.clone(),
            minecraft: self.minecraft(),
            contents,
        }
    }

    /// One entry per download of the pack, and one per side for the files taken out of it.
    pub fn included(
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
            let meta = file.meta.clone().unwrap_or_default();
            let contents = Entry {
                output: vec![unmarked(file)],
                ..Entry::default()
            };

            self.of_pack(include, meta, contents)
        });
        let mut entries: Vec<TargetEntry> = downloads.collect();
        self.refuse_what_cannot_be_downloaded(&kept)?;

        let mut pack = locked.input.clone();
        pack.retain(|_, input| !input.output.is_empty());
        for side in [Side::Both, Side::Client, Side::Server] {
            let files: Vec<File> = kept
                .iter()
                .filter(|file| file.url.is_none() && file.addon.is_none())
                .filter(|file| file.meta.clone().unwrap_or_default().side() == side)
                .map(|file| unmarked(file))
                .collect();
            if files.is_empty() {
                continue;
            }
            let meta = AddonMeta {
                side: side.narrowed(),
                ..AddonMeta::default()
            };
            let contents = Entry {
                input: pack.clone(),
                output: files,
                ..Entry::default()
            };
            entries.push(self.of_pack(include, meta, contents));
        }

        Ok(entries)
    }

    pub fn stored_use(&self, addon: &Addon, contents: &Entry) -> Entry {
        let written = addon.source.line();
        let mut stored = contents.clone();
        stored.addon = stored.addon.filter(|exact| exact.line() != written);

        stored
    }

    pub fn stored_include(&self, include: &Include, contents: &Entry) -> Entry {
        let excluded: Vec<String> = include
            .pack()
            .excludes
            .iter()
            .map(|exclude| exclude.lock_key(&[]))
            .collect();
        let mut stored = contents.clone();
        stored
            .input
            .retain(|key, input| !input.output.is_empty() || excluded.contains(key));

        stored
    }

    /// Local inputs are read on every run, so they are not kept, and the output only says
    /// where each file comes from.
    pub fn stored_package(&self, package: &Package, contents: &Entry) -> Entry {
        let input = package
            .inputs
            .iter()
            .filter(|input| input.value.is_pinned_by_lockfile())
            .filter_map(|input| {
                let key = input.value.lock_key(self.platforms);
                let written = input.value.line();
                let mut held = contents.input.get(&key)?.clone();
                held.addon = held.addon.filter(|exact| exact.line() != written);

                Some((key, held))
            })
            .collect();
        let output = contents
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

    fn of_pack(&self, include: &Include, meta: AddonMeta, contents: Entry) -> TargetEntry {
        TargetEntry {
            declared_as: DeclaredAs::Include(include.clone()),
            label: include.label(),
            directory: RelativePath::root(),
            meta,
            minecraft: self.minecraft(),
            contents,
        }
    }

    fn refuse_what_cannot_be_downloaded(&self, files: &[&File]) -> Result<(), ProviderError> {
        let refused = files.iter().find(|file| {
            let meta = file.meta.clone().unwrap_or_default();

            file.url.is_none() && file.addon.is_some() && meta.installs_on(self.side)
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
