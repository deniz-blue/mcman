use std::{
    fmt::{self, Display},
    path::{Component, Path, PathBuf},
    str::FromStr,
};

use miette::Diagnostic;
use serde::{de, Deserialize, Deserializer, Serialize, Serializer};
use thiserror::Error;

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RelativePath(PathBuf);

#[derive(Debug, Error, Diagnostic)]
pub enum RelativePathError {
    #[error("`{path}` is absolute, but it must be relative")]
    #[diagnostic(code(mcman::absolute_path))]
    Absolute { path: String },

    #[error("`{path}` goes up a directory with `..`")]
    #[diagnostic(code(mcman::parent_directory_path))]
    ParentDirectory { path: String },
}

impl RelativePath {
    pub fn root() -> Self {
        Self::default()
    }

    pub fn parse(text: &str) -> Result<Self, RelativePathError> {
        Path::new(text)
            .components()
            .filter_map(|component| match component {
                Component::Normal(name) => Some(Ok(name)),
                Component::CurDir => None,
                Component::ParentDir => Some(Err(RelativePathError::ParentDirectory {
                    path: text.to_owned(),
                })),
                Component::RootDir | Component::Prefix(_) => {
                    Some(Err(RelativePathError::Absolute {
                        path: text.to_owned(),
                    }))
                }
            })
            .collect::<Result<PathBuf, _>>()
            .map(Self)
    }

    pub fn is_root(&self) -> bool {
        self.0.as_os_str().is_empty()
    }

    pub fn join(&self, child: &RelativePath) -> RelativePath {
        Self(self.0.components().chain(child.0.components()).collect())
    }

    pub fn parent(&self) -> Option<RelativePath> {
        self.0.parent().map(|parent| Self(parent.to_path_buf()))
    }

    pub fn without_parent(&self) -> RelativePath {
        Self(self.0.file_name().map(PathBuf::from).unwrap_or_default())
    }

    pub fn with_extension(&self, extension: &str) -> RelativePath {
        Self(self.0.with_extension(extension))
    }

    pub fn file_name(&self) -> Option<&str> {
        self.0.file_name()?.to_str()
    }

    pub fn file_stem(&self) -> Option<&str> {
        self.0.file_stem()?.to_str()
    }

    pub fn as_path(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for RelativePath {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Display for RelativePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_root() {
            return f.write_str(".");
        }

        for (index, name) in self.0.iter().enumerate() {
            if index > 0 {
                f.write_str("/")?;
            }
            f.write_str(&name.to_string_lossy())?;
        }

        Ok(())
    }
}

impl FromStr for RelativePath {
    type Err = RelativePathError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::parse(text)
    }
}

impl Serialize for RelativePath {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for RelativePath {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(de::Error::custom)
    }
}
