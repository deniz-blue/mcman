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
    #[diagnostic(
        code(mcman::destination),
        help("use ssh://user@host/folder or ftp://user@host/folder")
    )]
    Unknown,

    #[error("put no password in the address")]
    #[diagnostic(
        code(mcman::destination_password),
        help("leave it out: an FTP password goes in `FTP_PASSWORD` or is asked for, and ssh takes a key from your agent or ~/.ssh/config")
    )]
    Password,

    #[error("say which host and which folder on it")]
    #[diagnostic(
        code(mcman::destination_folder),
        help("like ssh://user@host/srv/minecraft, or ssh://user@host/~/minecraft")
    )]
    Incomplete,

    #[error("say which user to log in as")]
    #[diagnostic(code(mcman::destination_user), help("like ftp://user@host/"))]
    NoUser,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination {
    Ssh(SshDestination),
    Ftp(FtpDestination),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SshDestination {
    pub user: Option<String>,
    pub host: String,
    pub port: Option<u16>,
    pub folder: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FtpDestination {
    pub user: String,
    pub host: String,
    pub port: Option<u16>,
    pub folder: String,
    pub requires_tls: bool,
}

impl FromStr for Destination {
    type Err = DestinationError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let url = Url::parse(text).map_err(|_| DestinationError::Unknown)?;
        if url.password().is_some() {
            return Err(DestinationError::Password);
        }
        let scheme = url.scheme();
        if !matches!(scheme, "ssh" | "ftp" | "ftps") {
            return Err(DestinationError::Unknown);
        }

        let host = match url.host() {
            Some(Host::Domain(name)) => decoded(name)?,
            Some(Host::Ipv4(address)) => address.to_string(),
            Some(Host::Ipv6(address)) => address.to_string(),
            None => return Err(DestinationError::Incomplete),
        };
        if host.is_empty() {
            return Err(DestinationError::Incomplete);
        }
        let user = match url.username() {
            "" => None,
            user => Some(decoded(user)?),
        };
        let port = url.port();
        let path = decoded(url.path().trim_end_matches('/'))?;

        if scheme == "ssh" {
            let folder = after_tilde(&path).unwrap_or(&path).to_owned();
            if folder.is_empty() {
                return Err(DestinationError::Incomplete);
            }

            return Ok(Self::Ssh(SshDestination {
                user,
                host,
                port,
                folder,
            }));
        }

        let folder = after_tilde(&path)
            .unwrap_or_else(|| path.strip_prefix('/').unwrap_or(&path))
            .to_owned();

        Ok(Self::Ftp(FtpDestination {
            user: user.ok_or(DestinationError::NoUser)?,
            host,
            port,
            folder,
            requires_tls: scheme == "ftps",
        }))
    }
}

fn after_tilde(path: &str) -> Option<&str> {
    let rest = path.strip_prefix("/~")?;

    (rest.is_empty() || rest.starts_with('/')).then(|| rest.trim_start_matches('/'))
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
            Self::Ftp(ftp) => ftp.fmt(f),
        }
    }
}

fn write_server(
    f: &mut fmt::Formatter<'_>,
    scheme: &str,
    user: Option<&str>,
    host: &str,
    port: Option<u16>,
) -> fmt::Result {
    write!(f, "{scheme}://")?;
    if let Some(user) = user {
        write!(f, "{user}@")?;
    }
    match host.contains(':') {
        true => write!(f, "[{host}]")?,
        false => f.write_str(host)?,
    }
    match port {
        Some(port) => write!(f, ":{port}"),
        None => Ok(()),
    }
}

impl Display for FtpDestination {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let scheme = if self.requires_tls { "ftps" } else { "ftp" };
        write_server(f, scheme, Some(&self.user), &self.host, self.port)?;

        match self.folder.strip_prefix('/') {
            Some(from_root) => write!(f, "/%2F{from_root}"),
            None => write!(f, "/{}", self.folder),
        }
    }
}

impl Display for SshDestination {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_server(f, "ssh", self.user.as_deref(), &self.host, self.port)?;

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
        let Ok(Destination::Ssh(parsed)) = "ssh://deniz@My-Server:2200/srv/mc%20two/".parse()
        else {
            panic!("an ssh address");
        };

        assert_eq!(parsed.user.as_deref(), Some("deniz"));
        assert_eq!(parsed.host, "My-Server");
        assert_eq!(parsed.port, Some(2200));
        assert_eq!(parsed.folder, "/srv/mc two");
        assert_eq!(read("ssh://[::1]/srv").as_deref(), Ok("ssh://[::1]/srv"));
    }

    #[test]
    fn a_folder_after_a_tilde_is_in_the_home_folder() {
        let Ok(Destination::Ssh(parsed)) = "ssh://host/~/minecraft/smp/".parse() else {
            panic!("an ssh address");
        };

        assert_eq!(parsed.folder, "minecraft/smp");
        assert_eq!(
            read("ssh://host/~/minecraft").as_deref(),
            Ok("ssh://host/~/minecraft")
        );
        assert_eq!(read("ssh://host/~//etc").as_deref(), Ok("ssh://host/~/etc"));
        assert_eq!(read("ssh://host/~mc").as_deref(), Ok("ssh://host/~mc"));
    }

    #[test]
    fn an_ftp_folder_starts_where_the_login_does_unless_it_says_the_root() {
        let folder = |text: &str| match text.parse::<Destination>() {
            Ok(Destination::Ftp(ftp)) => ftp.folder,
            other => panic!("{text}: {other:?}"),
        };

        assert_eq!(folder("ftp://me@host/"), "");
        assert_eq!(folder("ftp://me@host"), "");
        assert_eq!(folder("ftp://me@host/mc/smp/"), "mc/smp");
        assert_eq!(folder("ftp://me@host/~/mc"), "mc");
        assert_eq!(folder("ftp://me@host/%2Fsrv/mc"), "/srv/mc");
        for text in [
            "ftp://me@host/",
            "ftp://me@host:2121/mc",
            "ftp://me@host/%2Fsrv/mc",
            "ftps://me@[::1]/mc",
        ] {
            assert_eq!(read(text).as_deref(), Ok(text), "{text}");
        }
    }

    #[test]
    fn a_password_is_refused_and_not_repeated() {
        for scheme in ["ssh", "ftp", "ftps"] {
            let said = read(&format!("{scheme}://deniz:hunter2@host/srv")).expect_err("refused");

            assert!(said.contains("no password"), "{said}");
            assert!(!said.contains("hunter2"), "{said}");
        }
    }

    #[test]
    fn an_address_without_a_folder_or_of_another_kind_is_refused() {
        for text in [
            "ssh://host",
            "ssh://host/",
            "ssh://host/~",
            "ssh://host/~/",
            "ssh:///srv",
            "ftp://host/mc",
            "http://host/x",
            "srv",
        ] {
            assert!(read(text).is_err(), "{text}");
        }
    }
}
