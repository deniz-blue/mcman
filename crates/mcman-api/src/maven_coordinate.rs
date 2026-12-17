use std::{fmt, str::FromStr};

use miette::Diagnostic;
use serde::{Deserialize, Serialize};
use thiserror::Error;

const DEFAULT_EXTENSION: &str = "jar";

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct MavenCoordinate {
    pub group: String,
    pub artifact: String,
    pub version: String,
    pub classifier: Option<String>,
    pub extension: Option<String>,
}

#[derive(Debug, Error, Diagnostic)]
#[error("`{0}` is not `group:artifact:version[:classifier][@extension]`")]
#[diagnostic(code(mcman::maven_coordinate))]
pub struct MavenCoordinateError(String);

impl MavenCoordinate {
    pub fn extension(&self) -> &str {
        self.extension.as_deref().unwrap_or(DEFAULT_EXTENSION)
    }

    pub fn file_name(&self) -> String {
        let classifier = self
            .classifier
            .as_ref()
            .map(|classifier| format!("-{classifier}"))
            .unwrap_or_default();

        format!(
            "{}-{}{classifier}.{}",
            self.artifact,
            self.version,
            self.extension()
        )
    }

    pub fn directory(&self) -> String {
        format!(
            "{}/{}/{}",
            self.group.replace('.', "/"),
            self.artifact,
            self.version
        )
    }

    pub fn path(&self) -> String {
        format!("{}/{}", self.directory(), self.file_name())
    }
}

impl FromStr for MavenCoordinate {
    type Err = MavenCoordinateError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let invalid = || MavenCoordinateError(text.to_owned());
        let (coordinate, extension) = match text.rsplit_once('@') {
            Some((coordinate, extension)) => (coordinate, Some(extension)),
            None => (text, None),
        };
        let parts: Vec<&str> = coordinate.split(':').collect();

        if parts.iter().chain(&extension).any(|part| part.is_empty()) {
            return Err(invalid());
        }

        let [group, artifact, version, classifier @ ..] = parts.as_slice() else {
            return Err(invalid());
        };

        match classifier {
            [] | [_] => Ok(Self {
                group: (*group).to_owned(),
                artifact: (*artifact).to_owned(),
                version: (*version).to_owned(),
                classifier: classifier
                    .first()
                    .map(|classifier| (*classifier).to_owned()),
                extension: extension.map(str::to_owned),
            }),
            _ => Err(invalid()),
        }
    }
}

impl fmt::Display for MavenCoordinate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}:{}", self.group, self.artifact, self.version)?;

        if let Some(classifier) = &self.classifier {
            write!(f, ":{classifier}")?;
        }

        if let Some(extension) = &self.extension {
            write!(f, "@{extension}")?;
        }

        Ok(())
    }
}

impl TryFrom<String> for MavenCoordinate {
    type Error = MavenCoordinateError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<MavenCoordinate> for String {
    fn from(coordinate: MavenCoordinate) -> Self {
        coordinate.to_string()
    }
}
