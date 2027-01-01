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
    /// `held` has the locked answer of each input that is not looked up again, in the order
    /// the inputs are written.
    pub async fn resolve_package(
        &self,
        declaration: &Spanned<Package>,
        held: &[Option<Entry>],
        may_look_up: bool,
    ) -> Result<Entry, ResolveError> {
        let mut inputs = BTreeMap::new();

        for (input, held) in declaration.inputs.iter().zip(held) {
            let label = EntryNodeKind::Use.label(&input.value);
            let entry = match held {
                Some(held) => held.clone(),
                None if !may_look_up && input.value.is_pinned_by_lockfile() => {
                    return Err(ResolveError::not_locked(&label, input.span));
                }
                None => self
                    .resolve_input(&input.value)
                    .await
                    .map_err(|source| ResolveError::provider(&label, input.span, source))?,
            };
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

        if input.build(&entry)?.is_some() {
            return Err(ProviderError::NestedBuild);
        }

        Ok(entry)
    }
}
