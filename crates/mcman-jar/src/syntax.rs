use serde::de::DeserializeOwned;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SyntaxError {
    #[error("not valid JSON")]
    Json(#[from] serde_json::Error),
    #[error("not valid TOML")]
    Toml(#[from] Box<toml::de::Error>),
    #[error("not valid YAML")]
    Yaml(#[from] Box<serde_saphyr::Error>),
}

impl SyntaxError {
    pub fn explanation(&self) -> String {
        match self {
            Self::Json(error) => error.to_string(),
            Self::Toml(error) => error.message().to_owned(),
            Self::Yaml(error) => error
                .to_string()
                .lines()
                .next()
                .unwrap_or_default()
                .to_owned(),
        }
    }
}

/// Fabric and Forge allow line breaks inside JSON strings. YAML allows them too, and reads the rest of JSON.
pub fn json<T: DeserializeOwned>(text: &str) -> Result<T, SyntaxError> {
    serde_json::from_str(text).or_else(|error| yaml(text).map_err(|_| error.into()))
}

pub fn toml<T: DeserializeOwned>(text: &str) -> Result<T, SyntaxError> {
    Ok(toml::from_str(text).map_err(Box::new)?)
}

pub fn yaml<T: DeserializeOwned>(text: &str) -> Result<T, SyntaxError> {
    let options = serde_saphyr::options! {
        duplicate_keys: serde_saphyr::DuplicateKeyPolicy::LastWins,
    };

    Ok(serde_saphyr::from_str_with_options(text, options).map_err(Box::new)?)
}
