use mcman_model::{
    lockfile::{Locked, LockedTarget},
    manifest::EntryNodeKind,
};
use miette::{Diagnostic, LabeledSpan, Report, Result};
use thiserror::Error;

use crate::{broken::with_causes, error::ResolveError, reuse::EntryName};

#[derive(Debug, Error, Diagnostic)]
#[error("the lockfile does not match the manifest, and `--locked` was given:{list}")]
#[diagnostic(
    code(mcman::not_locked),
    help("Run `mcman update` to lock it, or build without `--locked`.")
)]
struct OutdatedLockfile {
    list: String,
    #[label(collection)]
    declarations: Vec<LabeledSpan>,
}

#[derive(Default)]
pub(super) struct Mismatches {
    declared: Vec<ResolveError>,
    elsewhere: Vec<String>,
}

impl Mismatches {
    pub fn compare_target(
        &mut self,
        name: &str,
        held: Option<&LockedTarget>,
        now: Option<&LockedTarget>,
        failed: &[String],
    ) {
        if held.is_none() {
            self.line(format!("target `{name}` is not locked"));
        }

        let lines_before = self.elsewhere.len();

        if let (Some(held), Some(now)) = (held, now) {
            let failed: Vec<&str> = failed.iter().map(String::as_str).collect();

            if held.platforms != now.platforms && !failed.contains(&"platform") {
                self.line(format!("`{name}` has other platforms locked"));
            }
            self.compare_entries(&held.addons, &now.addons, &failed, |source| {
                (source.entry_name(), EntryNodeKind::Use.label(source))
            });
            self.compare_entries(&held.includes, &now.includes, &failed, |include| {
                (include.entry_name(), include.label())
            });
            self.compare_entries(&held.packages, &now.packages, &failed, |package| {
                let label = EntryNodeKind::Package.label(&package.name);
                (package.name.clone(), label)
            });
        }

        let is_explained = !failed.is_empty() || self.elsewhere.len() > lines_before;
        if let (false, Some(held), Some(now)) = (is_explained, held, now) {
            if !held.has_the_same_contents_as(now) {
                self.line(format!("target `{name}` is not locked as it is declared"));
            }
        }
    }

    pub fn declare(&mut self, error: ResolveError, is_in_a_locked_target: bool) {
        if !is_in_a_locked_target && matches!(error, ResolveError::NotLocked { .. }) {
            return;
        }
        let is_declared = self
            .declared
            .iter()
            .any(|held| declaration(held) == declaration(&error));

        if !is_declared {
            self.declared.push(error);
        }
    }

    pub fn compare_target_names(&mut self, held: &[LockedTarget], now: &[LockedTarget]) {
        for locked in held {
            if !now.iter().any(|target| target.name == locked.name) {
                self.line(format!(
                    "target `{}` is locked, and no longer in the manifest",
                    locked.name
                ));
            }
        }
    }

    pub fn into_result(mut self) -> Result<()> {
        if self.elsewhere.is_empty() {
            match self.declared.len() {
                0 => return Ok(()),
                1 => return Err(self.declared.remove(0).into()),
                _ => {}
            }
        }

        let mut list = String::new();
        let mut declarations = Vec::new();

        for error in self.declared {
            let (label, at) = declaration(&error);
            declarations.push(LabeledSpan::new_with_span(None, at));
            list.push_str(&format!("\n- `{label}`"));
            if let ResolveError::Provider { source, .. } = error {
                list.push_str(&format!(": {}", with_causes(&Report::new(source))));
            }
        }
        for line in self.elsewhere {
            list.push_str(&format!("\n- {line}"));
        }

        Err(OutdatedLockfile { list, declarations }.into())
    }

    fn compare_entries<D: PartialEq>(
        &mut self,
        held: &[Locked<D>],
        now: &[Locked<D>],
        failed: &[&str],
        name_and_label: impl Fn(&D) -> (String, String),
    ) {
        for locked in held {
            let (name, label) = name_and_label(&locked.resolved);
            if failed.contains(&name.as_str()) {
                continue;
            }
            let found = now.iter().find(|entry| {
                entry.directory == locked.directory && entry.resolved == locked.resolved
            });

            match found {
                None => self.line(format!(
                    "`{label}` is locked, and no longer in the manifest"
                )),
                Some(entry) if entry != locked => {
                    self.line(format!("`{label}` has other settings locked"));
                }
                Some(_) => {}
            }
        }
    }

    fn line(&mut self, line: String) {
        if !self.elsewhere.contains(&line) {
            self.elsewhere.push(line);
        }
    }
}

fn declaration(error: &ResolveError) -> (&str, miette::SourceSpan) {
    match error {
        ResolveError::Provider {
            declaration, at, ..
        }
        | ResolveError::NotLocked { declaration, at } => (declaration, *at),
    }
}
