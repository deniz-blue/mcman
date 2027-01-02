use std::{
    fmt::{Debug, Display},
    io,
    path::{Path, PathBuf},
    pin::Pin,
};

use miette::Diagnostic;
use reqwest::{StatusCode, Url};
use reqwest_middleware::ClientWithMiddleware;
use thiserror::Error;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_stream::StreamExt;
use tokio_util::io::StreamReader;

use crate::fs::path_inside;

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum Location {
    Path(PathBuf),
    Url(Url),
}

impl Location {
    pub fn join(&self, reference: &str) -> Result<Self, LocationError> {
        if let Some(absolute) = Self::absolute(reference) {
            return Ok(absolute);
        }

        Ok(match self {
            Self::Path(path) => {
                let base = path.parent().unwrap_or_else(|| Path::new(""));
                Self::Path(path_clean::clean(base.join(reference)))
            }
            Self::Url(url) => {
                let joined = url.join(reference).map_err(|source| LocationError::Join {
                    location: self.clone(),
                    reference: reference.to_owned(),
                    source,
                })?;
                Self::Url(joined)
            }
        })
    }

    pub fn file_beside(&self, name: &str) -> Result<Self, LocationError> {
        let Self::Path(path) = self else {
            return self.join(&format!("./{name}"));
        };
        let folder = path_clean::clean(path.parent().unwrap_or_else(|| Path::new("")));

        match path_inside(&folder, name) {
            Ok(found) => Ok(Self::Path(path_clean::clean(found))),
            Err(source) => Err(Self::Path(folder.join(name)).io(source)),
        }
    }

    pub fn check_stays_in_its_folder(&self) -> Result<(), LocationError> {
        if let Self::Path(path) = self {
            if let Some(name) = path.file_name() {
                self.file_beside(&name.to_string_lossy())?;
            }
        }

        Ok(())
    }

    pub fn relative_to_working_directory(text: &str) -> Result<Self, LocationError> {
        if let Some(absolute) = Self::absolute(text) {
            return Ok(absolute);
        }

        match std::path::absolute(text) {
            Ok(path) => Ok(Self::Path(path)),
            Err(source) => Err(Self::Path(PathBuf::from(text)).io(source)),
        }
    }

    fn absolute(text: &str) -> Option<Self> {
        match Url::parse(text) {
            Ok(url) if url.has_host() => Some(Self::Url(url)),
            _ => Path::new(text)
                .is_absolute()
                .then(|| Self::Path(PathBuf::from(text))),
        }
    }

    pub async fn read(
        &self,
        http: &ClientWithMiddleware,
    ) -> Result<Pin<Box<dyn AsyncRead + Send>>, LocationError> {
        match self {
            Self::Path(path) => {
                let file = tokio::fs::File::open(path)
                    .await
                    .map_err(|source| self.io(source))?;
                Ok(Box::pin(file))
            }
            Self::Url(url) => {
                let response = http
                    .get(url.clone())
                    .send()
                    .await
                    .map_err(|source| self.request(source))?
                    .error_for_status()
                    .map_err(|source| self.request(source.into()))?;
                let body = response
                    .bytes_stream()
                    .map(|chunk| chunk.map_err(io::Error::other));
                Ok(Box::pin(StreamReader::new(body)))
            }
        }
    }

    pub async fn read_bytes(&self, http: &ClientWithMiddleware) -> Result<Vec<u8>, LocationError> {
        let mut bytes = Vec::new();
        self.copy_to(http, &mut bytes).await?;
        Ok(bytes)
    }

    pub async fn copy_to<W: AsyncWrite + Unpin + ?Sized>(
        &self,
        http: &ClientWithMiddleware,
        writer: &mut W,
    ) -> Result<u64, LocationError> {
        let mut reader = self.read(http).await?;
        tokio::io::copy(&mut reader, writer)
            .await
            .map_err(|source| self.io(source))
    }

    fn io(&self, source: io::Error) -> LocationError {
        LocationError::Io {
            location: self.clone(),
            source,
        }
    }

    fn request(&self, source: reqwest_middleware::Error) -> LocationError {
        LocationError::Request {
            location: self.clone(),
            source,
        }
    }
}

impl LocationError {
    pub fn is_not_found(&self) -> bool {
        match self {
            Self::Io { source, .. } => source.kind() == io::ErrorKind::NotFound,
            Self::Request { source, .. } => source.status() == Some(StatusCode::NOT_FOUND),
            Self::Join { .. } => false,
        }
    }
}

impl From<String> for Location {
    fn from(text: String) -> Self {
        Self::absolute(&text).unwrap_or_else(|| Self::Path(PathBuf::from(text)))
    }
}

impl Debug for Location {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Path(path) => f.debug_tuple("Path").field(path).finish(),
            Self::Url(url) => f.debug_tuple("Url").field(&url.as_str()).finish(),
        }
    }
}

impl Display for Location {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Path(path) => f.write_str(&path.display().to_string()),
            Self::Url(url) => f.write_str(url.as_str()),
        }
    }
}

#[derive(Debug, Error, Diagnostic)]
pub enum LocationError {
    #[error("`{reference}` does not sit next to `{location}`")]
    #[diagnostic(code(mcman::location_join))]
    Join {
        location: Location,
        reference: String,
        #[source]
        source: url::ParseError,
    },

    #[error("could not read `{location}`")]
    #[diagnostic(code(mcman::location_io))]
    Io {
        location: Location,
        #[source]
        source: io::Error,
    },

    #[error("could not fetch `{location}`")]
    #[diagnostic(code(mcman::location_request))]
    Request {
        location: Location,
        #[source]
        source: reqwest_middleware::Error,
    },
}
