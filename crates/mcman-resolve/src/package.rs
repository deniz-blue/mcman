use std::collections::BTreeMap;

use mcman_kdl::Spanned;
use mcman_model::{
    addons::AddonSource,
    lockfile::Entry,
    manifest::{EntryNodeKind, Package},
};

use crate::{
    addon::{ResolveAddon, ResolveContext},
    error::{ProviderError, ResolveError},
    locking::LockKey,
    outputs::PackageOutput,
};

impl ResolveContext<'_> {
    pub async fn resolve_package(
        &self,
        declaration: &Spanned<Package>,
        held_inputs: &[Option<Entry>],
        may_look_up: bool,
    ) -> Result<Entry, ResolveError> {
        let mut inputs = BTreeMap::new();

        for (input, held) in declaration.inputs.iter().zip(held_inputs) {
            let source = &input.value.source;
            let label = EntryNodeKind::Use.label(source);
            let mut entry = match held {
                Some(held) => held.clone(),
                None if !may_look_up && source.is_pinned_by_lockfile() => {
                    return Err(ResolveError::not_locked(&label, input.span));
                }
                None => self
                    .resolve_input(source)
                    .await
                    .map_err(|source| ResolveError::provider(&label, input.span, source))?,
            };
            entry.directory = input.value.directory.clone();
            inputs.insert(input.value.lock_key(self.platforms), entry);
        }

        let output = PackageOutput::of(declaration, self.platforms, &inputs)
            .files()
            .map_err(|source| {
                let label = EntryNodeKind::Package.label(&declaration.name);

                ResolveError::provider(&label, declaration.span, source)
            })?;

        Ok(Entry {
            input: inputs,
            output,
            ..Entry::default()
        })
    }

    async fn resolve_input(&self, input: &AddonSource) -> Result<Entry, ProviderError> {
        let entry = input.resolve(self).await?.entry;

        if input.needed_build(&entry)?.is_some() {
            return Err(ProviderError::NestedBuild);
        }

        Ok(entry)
    }
}
