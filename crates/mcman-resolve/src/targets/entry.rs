use std::sync::Arc;

use mcman_kdl::Spanned;
use mcman_model::{
    addons::Addon,
    lockfile::Entry,
    manifest::{EntryNodeKind, Exclude, Include, Package},
    platform::Platform,
};
use mcman_output::{Amount, TaskHandle};

use crate::{
    addon::{ResolveAddon, ResolveContext, ResolvedAddon},
    downloads::EntryDownloads,
    error::{ProviderError, ResolveError},
    include::resolve_include,
    locking::LockKey,
    resolved_once::{ResolvedOnce, SharedResult},
    reuse::{resolve_again, EntryName, NewlyResolved},
    targets::ResolveRun,
};

pub(super) type IncludeKey<'a> = (String, &'a [Exclude]);

pub(super) struct EntryAttempt {
    pub entry: Option<Entry>,
    pub error: Option<Arc<ResolveError>>,
}

impl EntryAttempt {
    fn locked(entry: Entry) -> Self {
        Self {
            entry: Some(entry),
            error: None,
        }
    }

    fn resolved_or_held(result: SharedResult<Entry>, held: Option<Entry>) -> Self {
        match result {
            Ok(resolved) => Self::locked(resolved),
            Err(error) => Self {
                entry: held,
                error: Some(error),
            },
        }
    }
}

pub(super) fn include_key<'a>(include: &'a Include, platforms: &[Platform]) -> IncludeKey<'a> {
    (include.lock_key(platforms), &include.excludes)
}

impl<'a> ResolveRun<'a> {
    pub(super) async fn locked_or_resolved_addon(
        &self,
        once: &ResolvedOnce<'a, String, Entry>,
        addon: &Spanned<Addon>,
        platforms: &[Platform],
    ) -> EntryAttempt {
        let held = self.held.addon(&addon.value, platforms);
        if let Some(locked) = self.reuse.held(&addon.value, held.as_ref()) {
            return EntryAttempt::locked(locked);
        }
        let key = addon.value.source.lock_key(platforms);
        let result = once.resolve(&key, &self.limit, |users| async move {
            let name = addon.value.entry_name();
            let task = self.task(name.clone(), users);
            let label = EntryNodeKind::Use.label(&addon.source);
            let resolve = async |task: &TaskHandle| -> Result<_, ProviderError> {
                let context = self.context(platforms, task);
                let resolved = addon.source.resolve(&context).await?;

                Ok(shown_with_version(name, resolved))
            };

            if addon.source.is_pinned_by_lockfile() {
                self.reuse
                    .resolve_new(task, label, addon.span, resolve)
                    .await
            } else {
                resolve_again(task, label, addon.span, resolve).await
            }
        });

        EntryAttempt::resolved_or_held(result.await, held)
    }

    pub(super) async fn locked_or_resolved_include(
        &self,
        once: &ResolvedOnce<'a, IncludeKey<'a>, Entry>,
        include: &'a Spanned<Include>,
        platforms: &[Platform],
    ) -> EntryAttempt {
        let held = self.held.include(&include.value, platforms).cloned();
        let reusable = self.reuse.held(&include.value, held.as_ref());
        let is_local = !include.value.source.is_pinned_by_lockfile();
        let may_have_changed = is_local && self.reuse.resolves();
        let looked_up_all = |locked: &&Entry| {
            let excludes = include.value.excludes.iter();
            let mut looked_up = excludes.filter(|it| it.needs_lookup());

            looked_up.all(|it| locked.input.contains_key(&it.lock_key(&[])))
        };
        let unchanged = reusable.as_ref().filter(|_| !may_have_changed);
        if let Some(locked) = unchanged.filter(looked_up_all) {
            return EntryAttempt::locked(locked.clone());
        }
        let key = include_key(&include.value, platforms);
        let result = once.resolve(&key, &self.limit, |users| async move {
            let name = include.value.entry_name();
            let task = self.task(name.clone(), users);
            let resolve = async |task: &TaskHandle| -> Result<_, ProviderError> {
                let context = self.context(platforms, task);
                let previous = reusable.as_ref();
                let entry = resolve_include(&context, &include.value, previous).await?;

                Ok(NewlyResolved {
                    size: size_of(&entry).filter(|_| previous != Some(&entry)),
                    resolved: entry,
                    shown_as: name,
                })
            };

            self.reuse
                .resolve_new(task, include.value.label(), include.span, resolve)
                .await
        });

        EntryAttempt::resolved_or_held(result.await, held)
    }

    pub(super) async fn locked_or_resolved_package(
        &self,
        once: &ResolvedOnce<'a, String, Entry>,
        declaration: &Spanned<Package>,
        platforms: &[Platform],
    ) -> EntryAttempt {
        let package = &declaration.value;
        let held = self.held.package(package, platforms);
        let key = package.lock_key(platforms);
        let reuses = self.reuse.reuses(&package.name);
        let complete = held.as_ref().filter(|held| {
            reuses
                && !package.reads_local_files()
                && package
                    .inputs
                    .iter()
                    .all(|input| held.input.contains_key(&input.value.lock_key(platforms)))
        });
        if let Some(locked) = complete {
            return EntryAttempt::locked(locked.clone());
        }
        let held_inputs = package.inputs.iter().map(|input| {
            let is_asked_again = !reuses || !input.value.source.is_pinned_by_lockfile();

            (!is_asked_again)
                .then(|| self.held.package_input(&key, &input.value, platforms))
                .flatten()
        });
        let held_inputs: Vec<Option<Entry>> = held_inputs.collect();
        let is_written = held.is_some();
        let result = once.resolve(&key, &self.limit, |users| async move {
            let task = self.task(package.name.clone(), users);
            let label = EntryNodeKind::Package.label(&package.name);
            let may_look_up = self.reuse.resolves();
            let resolve = async |task: &TaskHandle| -> Result<_, ResolveError> {
                if !may_look_up && !is_written {
                    let label = EntryNodeKind::Package.label(&package.name);

                    return Err(ResolveError::not_locked(&label, declaration.span));
                }
                let context = self.context(platforms, task);
                let entry = context
                    .resolve_package(declaration, &held_inputs, may_look_up)
                    .await?;

                Ok(NewlyResolved {
                    resolved: entry,
                    shown_as: package.name.clone(),
                    size: None,
                })
            };

            if package.reads_local_files() {
                resolve_again(task, label, declaration.span, resolve).await
            } else {
                self.reuse
                    .resolve_new(task, label, declaration.span, resolve)
                    .await
            }
        });

        EntryAttempt::resolved_or_held(result.await, held)
    }

    fn context<'c>(
        &'c self,
        platforms: &'c [Platform],
        task: &'c TaskHandle,
    ) -> ResolveContext<'c> {
        ResolveContext {
            app: self.app,
            manifest: self.manifest,
            platforms,
            this_run: self.this_run,
            parent: task,
        }
    }
}

fn shown_with_version(name: String, resolved: ResolvedAddon) -> NewlyResolved<Entry> {
    let version = resolved.version_number.or_else(|| {
        let exact = resolved.entry.addon.as_ref()?;

        EntryDownloads::of(&resolved.entry).version_label(Some(exact))
    });
    let shown_as = match version {
        Some(version) => format!("{name} {version}"),
        None => name,
    };

    NewlyResolved {
        size: size_of(&resolved.entry),
        resolved: resolved.entry,
        shown_as,
    }
}

fn size_of(entry: &Entry) -> Option<Amount> {
    let total = entry.download_size();

    (total > 0).then_some(Amount::Bytes(total))
}
