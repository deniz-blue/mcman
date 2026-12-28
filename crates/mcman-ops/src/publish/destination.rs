use std::{
    fmt::{self, Display},
    str::FromStr,
};

use miette::Diagnostic;
use percent_encoding::percent_decode_str;
use thiserror::Error;
use url::{Host, Url};

#[derive(Debug, Error, Diagnostic)]
pub enum DestinationError {
    #[error("that is not a place mcman can publish to")]
    #[diagnostic(code(mcman::destination), help("use ssh://user@host/folder"))]
    Unknown,

    #[error("put no password in the address")]
    #[diagnostic(
        code(mcman::destination_password),
        help("ssh takes a key from your agent or ~/.ssh/config, and asks for a password itself")
    )]
    Password,

    #[error("say which host and which folder on it")]
    #[diagnostic(
        code(mcman::destination_folder),
        help("like ssh://user@host/srv/minecraft, or ssh://user@host/~/minecraft")
    )]
    Incomplete,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination {
    Ssh(SshDestination),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SshDestination {
    pub user: Option<String>,
    pub host: String,
    pub port: Option<u16>,
    pub folder: String,
}

impl FromStr for Destination {
    type Err = DestinationError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let url = Url::parse(text).map_err(|_| DestinationError::Unknown)?;
        if url.password().is_some() {
            return Err(DestinationError::Password);
        }
        if url.scheme() != "ssh" {
            return Err(DestinationError::Unknown);
        }

        let host = match url.host() {
            Some(Host::Domain(name)) => decoded(name)?,
            Some(Host::Ipv4(address)) => address.to_string(),
            Some(Host::Ipv6(address)) => address.to_string(),
            None => return Err(DestinationError::Incomplete),
        };
        let path = decoded(url.path().trim_end_matches('/'))?;
        let folder = match path.strip_prefix("/~") {
            Some(rest) if rest.is_empty() || rest.starts_with('/') => {
                rest.trim_start_matches('/').to_owned()
            }
            _ => path,
        };
        if host.is_empty() || folder.is_empty() {
            return Err(DestinationError::Incomplete);
        }
        let user = match url.username() {
            "" => None,
            user => Some(decoded(user)?),
        };

        Ok(Self::Ssh(SshDestination {
            user,
            host,
            port: url.port(),
            folder,
        }))
    }
}

fn decoded(text: &str) -> Result<String, DestinationError> {
    percent_decode_str(text)
        .decode_utf8()
        .map(|decoded| decoded.into_owned())
        .map_err(|_| DestinationError::Unknown)
}

impl Display for Destination {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ssh(ssh) => ssh.fmt(f),
        }
    }
}

impl Display for SshDestination {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ssh://")?;
        if let Some(user) = &self.user {
            write!(f, "{user}@")?;
        }
        match self.host.contains(':') {
            true => write!(f, "[{}]", self.host)?,
            false => f.write_str(&self.host)?,
        }
        if let Some(port) = self.port {
            write!(f, ":{port}")?;
        }

        match self.folder.starts_with('/') {
            true => f.write_str(&self.folder),
            false => write!(f, "/~/{}", self.folder),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Result<String, String> {
        text.parse::<Destination>()
            .map(|destination| destination.to_string())
            .map_err(|error| error.to_string())
    }

    #[test]
    fn an_ssh_address_names_a_host_and_a_folder() {
        let Destination::Ssh(parsed) = "ssh://deniz@My-Server:2200/srv/mc%20two/"
            .parse()
            .expect("an address");

        assert_eq!(parsed.user.as_deref(), Some("deniz"));
        assert_eq!(parsed.host, "My-Server");
        assert_eq!(parsed.port, Some(2200));
        assert_eq!(parsed.folder, "/srv/mc two");
        assert_eq!(read("ssh://[::1]/srv").as_deref(), Ok("ssh://[::1]/srv"));
    }

    #[test]
    fn a_folder_after_a_tilde_is_in_the_home_folder() {
        let Destination::Ssh(parsed) = "ssh://host/~/minecraft/smp/".parse().expect("an address");

        assert_eq!(parsed.folder, "minecraft/smp");
        assert_eq!(
            read("ssh://host/~/minecraft").as_deref(),
            Ok("ssh://host/~/minecraft")
        );
        assert_eq!(read("ssh://host/~//etc").as_deref(), Ok("ssh://host/~/etc"));
        assert_eq!(read("ssh://host/~mc").as_deref(), Ok("ssh://host/~mc"));
    }

    #[test]
    fn a_password_is_refused_and_not_repeated() {
        let said = read("ssh://deniz:hunter2@host/srv").expect_err("refused");

        assert!(said.contains("no password"), "{said}");
        assert!(!said.contains("hunter2"), "{said}");
    }

    #[test]
    fn an_address_without_a_folder_or_of_another_kind_is_refused() {
        for text in [
            "ssh://host",
            "ssh://host/",
            "ssh://host/~",
            "ssh://host/~/",
            "ssh:///srv",
            "http://host/x",
            "srv",
        ] {
            assert!(read(text).is_err(), "{text}");
        }
    }
}
