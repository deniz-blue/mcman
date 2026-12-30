use std::path::{Path, PathBuf};

use mcman_ops::publish::certificate::CertificateFingerprint;
use mcman_resolve::context::Credentials;
use miette::{Diagnostic, IntoDiagnostic, Result};
use thiserror::Error;

#[derive(Debug, confique::Config)]
pub struct Config {
    pub store: Option<PathBuf>,

    #[config(env = "CURSEFORGE_API_KEY")]
    pub curseforge_api_key: Option<String>,

    #[config(env = "GITHUB_TOKEN")]
    pub github_token: Option<String>,

    #[config(env = "FTP_PASSWORD")]
    pub ftp_password: Option<String>,

    #[config(env = "FTP_CERTIFICATE_SHA256")]
    pub ftp_certificate_sha256: Option<CertificateFingerprint>,

    #[config(env = "MODRINTH_TOKEN")]
    pub modrinth_token: Option<String>,

    #[config(env = "CURSEFORGE_UPLOAD_TOKEN")]
    pub curseforge_upload_token: Option<String>,
}

#[derive(Debug, Error, Diagnostic)]
pub enum ConfigError {
    #[error("no home directory to place mcman's files under")]
    #[diagnostic(code(mcman::no_home))]
    NoHome,
}

impl Config {
    pub fn load() -> Result<Self> {
        let path = dirs::config_dir()
            .ok_or(ConfigError::NoHome)?
            .join("mcman")
            .join("config.toml");

        confique::Config::builder()
            .env()
            .file(path)
            .load()
            .into_diagnostic()
    }

    pub fn credentials(&self) -> Credentials {
        Credentials {
            curseforge_api_key: self.curseforge_api_key.clone(),
            github_token: self.github_token.clone(),
            ftp_password: self.ftp_password.clone(),
            modrinth_token: self.modrinth_token.clone(),
            curseforge_upload_token: self.curseforge_upload_token.clone(),
        }
    }

    pub fn store_path(&self, flag: Option<&Path>) -> Result<PathBuf> {
        if let Some(path) = flag {
            return Ok(path.to_owned());
        }

        if let Some(path) = &self.store {
            return Ok(path.clone());
        }

        Ok(dirs::cache_dir().ok_or(ConfigError::NoHome)?.join("mcman"))
    }
}
