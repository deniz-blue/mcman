use mcman_editing::addable::{kind_label, ADDABLE_KINDS};
use mcman_model::addons::AddonKind;
use std::{io, path::Path};

use serde::{Deserialize, Serialize};

use crate::icons::IconSet;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum VersionStyle {
    #[default]
    Numbers,
    AsWritten,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SortOrder {
    #[default]
    File,
    Name,
}

mod kdl_type_name {
    use mcman_editing::addable::addable_kind;
    use mcman_model::addons::AddonKind;
    use serde::{de::Error, Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(kind: &AddonKind, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(kind.type_name())
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<AddonKind, D::Error> {
        let written = String::deserialize(from)?;

        addable_kind(&written)
            .ok_or_else(|| D::Error::custom(format!("cannot add from `{written}`")))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Settings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icons: Option<IconSet>,
    pub versions: VersionStyle,
    pub sort: SortOrder,
    #[serde(with = "kdl_type_name")]
    pub add_from: AddonKind,
    pub preview_before_saving: bool,
    pub mouse: bool,
    pub images: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            icons: None,
            versions: VersionStyle::default(),
            sort: SortOrder::default(),
            add_from: AddonKind::Modrinth,
            preview_before_saving: true,
            mouse: true,
            images: true,
        }
    }
}

impl Settings {
    pub fn load(file: &Path) -> (Settings, Option<String>) {
        let problem = |error: String| format!("using default settings, {error}");

        match std::fs::read_to_string(file) {
            Ok(text) => match toml::from_str(&text) {
                Ok(settings) => (settings, None),
                Err(error) => {
                    let line = error.message();
                    (
                        Settings::default(),
                        Some(problem(format!("{}: {line}", file.display()))),
                    )
                }
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => (Settings::default(), None),
            Err(error) => (
                Settings::default(),
                Some(problem(format!("{}: {error}", file.display()))),
            ),
        }
    }

    pub fn save(&self, file: &Path) -> io::Result<()> {
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let text = toml::to_string_pretty(self).map_err(io::Error::other)?;

        std::fs::write(file, text)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Icons,
    Versions,
    Sort,
    AddFrom,
    Saving,
    Mouse,
    Images,
}

impl Setting {
    pub fn label(self) -> &'static str {
        match self {
            Self::Icons => "icons",
            Self::Versions => "versions",
            Self::Sort => "sort",
            Self::AddFrom => "add from",
            Self::Saving => "show changes before saving",
            Self::Mouse => "mouse",
            Self::Images => "images",
        }
    }

    pub fn opens_a_page(self) -> bool {
        self.choices().len() > 2
    }

    pub fn choices(self) -> Vec<&'static str> {
        match self {
            Self::Icons => IconSet::ALL.map(IconSet::name).to_vec(),
            Self::Versions => vec!["numbers", "as written"],
            Self::Sort => vec!["file order", "name"],
            Self::AddFrom => ADDABLE_KINDS.map(kind_label).to_vec(),
            Self::Saving | Self::Mouse | Self::Images => vec!["on", "off"],
        }
    }

    pub fn chosen(self, settings: &Settings, icons_in_use: IconSet) -> usize {
        match self {
            Self::Icons => icons_in_use as usize,
            Self::Versions => settings.versions as usize,
            Self::Sort => settings.sort as usize,
            Self::AddFrom => ADDABLE_KINDS
                .iter()
                .position(|kind| *kind == settings.add_from)
                .unwrap_or_default(),
            Self::Saving => usize::from(!settings.preview_before_saving),
            Self::Mouse => usize::from(!settings.mouse),
            Self::Images => usize::from(!settings.images),
        }
    }

    pub fn choose(self, settings: &mut Settings, choice: usize) {
        match self {
            Self::Icons => settings.icons = Some(IconSet::ALL[choice]),
            Self::Versions => {
                settings.versions = [VersionStyle::Numbers, VersionStyle::AsWritten][choice];
            }
            Self::Sort => settings.sort = [SortOrder::File, SortOrder::Name][choice],
            Self::AddFrom => settings.add_from = ADDABLE_KINDS[choice],
            Self::Saving => settings.preview_before_saving = choice == 0,
            Self::Mouse => settings.mouse = choice == 0,
            Self::Images => settings.images = choice == 0,
        }
    }
}
