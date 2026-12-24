use mcman_model::flat::{FlatManifest, FlatTarget};
use miette::{bail, Result};

pub enum TargetSelection {
    All,
    Named(Vec<String>),
}

impl TargetSelection {
    pub fn from_names(names: Vec<String>) -> Self {
        match names.is_empty() {
            true => Self::All,
            false => Self::Named(names),
        }
    }

    pub fn select<'f>(&self, flat: &'f FlatManifest) -> Result<Vec<&'f FlatTarget>> {
        self.check_names(flat)?;

        Ok(flat
            .targets
            .iter()
            .filter(|target| self.includes(&target.target.name))
            .collect())
    }

    pub(crate) fn includes(&self, name: &str) -> bool {
        match self {
            Self::All => true,
            Self::Named(names) => names.iter().any(|named| named == name),
        }
    }

    fn check_names(&self, flat: &FlatManifest) -> Result<()> {
        let Self::Named(names) = self else {
            return Ok(());
        };

        for name in names {
            if !flat
                .targets
                .iter()
                .any(|target| &target.target.name == name)
            {
                bail!("there is no target named `{name}`");
            }
        }

        Ok(())
    }
}
