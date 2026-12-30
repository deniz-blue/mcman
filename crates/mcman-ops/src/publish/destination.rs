use std::{
    borrow::Cow,
    fmt::{self, Display},
    str::FromStr,
};

use mcman_model::manifest::TargetType;
use miette::{miette, Diagnostic, Result};
use percent_encoding::percent_decode_str;
use thiserror::Error;
use url::{Host, Url};

use crate::publish::certificate::CertificateFingerprint;
use mcman_resolve::context::Credentials;

#[derive(Debug, Error, Diagnostic)]
pub enum DestinationError {
    #[error("that is not a place mcman can publish to")]
    #[diagnostic(
        code(mcman::destination),
        help("use ssh://user@host/folder, ftp://user@host/folder, modrinth:project, curseforge:123456 or github:owner/repository")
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

    #[error("say which project on Modrinth")]
    #[diagnostic(
        code(mcman::destination_modrinth),
        help("like modrinth:my-pack, the last part of the project's address")
    )]
    ModrinthProject,

    #[error("say which project on CurseForge, by its number")]
    #[diagnostic(
        code(mcman::destination_curseforge),
        help("like curseforge:123456, the Project ID on the project's page")
    )]
    CurseForgeProject,

    #[error("say which repository on GitHub")]
    #[diagnostic(code(mcman::destination_github), help("like github:owner/repository"))]
    GitHubRepository,

    #[error("say which user to log in as")]
    #[diagnostic(code(mcman::destination_user), help("like ftp://user@host/"))]
    NoUser,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination {
    Server(ServerDestination),
    Release(ReleasePage),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerDestination {
    Ssh(SshDestination),
    Ftp(FtpDestination),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReleasePage {
    Modrinth { project: String },
    CurseForge { project: u64 },
    GitHub { owner: String, repository: String },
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
    pub pinned_certificate: Option<CertificateFingerprint>,
}

impl FromStr for Destination {
    type Err = DestinationError;

    fn from_str(text: &str) -> std::result::Result<Self, Self::Err> {
        if let Some(project) = text.strip_prefix("modrinth:") {
            let unfit =
                |character: char| character.is_whitespace() || "/\\?#%:".contains(character);
            if project.is_empty() || project.contains(unfit) {
                return Err(DestinationError::ModrinthProject);
            }

            return Ok(Self::Release(ReleasePage::Modrinth {
                project: project.to_owned(),
            }));
        }

        if let Some(project) = text.strip_prefix("curseforge:") {
            let project = project
                .parse()
                .map_err(|_| DestinationError::CurseForgeProject)?;

            return Ok(Self::Release(ReleasePage::CurseForge { project }));
        }

        if let Some(named) = text.strip_prefix("github:") {
            let is_name = |name: &str| {
                !matches!(name, "" | "." | "..")
                    && name.chars().all(|character| {
                        character.is_ascii_alphanumeric() || "-_.".contains(character)
                    })
            };
            let Some((owner, repository)) = named
                .split_once('/')
                .filter(|(owner, repository)| is_name(owner) && is_name(repository))
            else {
                return Err(DestinationError::GitHubRepository);
            };

            return Ok(Self::Release(ReleasePage::GitHub {
                owner: owner.to_owned(),
                repository: repository.to_owned(),
            }));
        }

        text.parse().map(Self::Server)
    }
}

impl ReleasePage {
    pub fn site(&self) -> &'static str {
        match self {
            Self::Modrinth { .. } => "Modrinth",
            Self::CurseForge { .. } => "CurseForge",
            Self::GitHub { .. } => "GitHub",
        }
    }

    fn takes(&self) -> &'static [TargetType] {
        match self {
            Self::Modrinth { .. } => &[TargetType::Mrpack],
            Self::CurseForge { .. } => &[TargetType::CurseForge],
            Self::GitHub { .. } => &[TargetType::Mrpack, TargetType::CurseForge],
        }
    }

    pub fn check_accepts(&self, target: &str, kind: TargetType) -> Result<()> {
        if self.takes().contains(&kind) {
            return Ok(());
        }
        let wanted: Vec<String> = self
            .takes()
            .iter()
            .map(|kind| format!("`{kind}`"))
            .collect();

        Err(miette!(
            "`{target}` is a `{kind}` target, and {} takes {} target",
            self.site(),
            wanted.join(" or ")
        ))
    }

    pub fn require_token<'a>(&self, credentials: &'a Credentials) -> Result<&'a str> {
        match self {
            Self::Modrinth { .. } => credentials.modrinth_token.as_deref().ok_or_else(|| {
                miette!(
                    help = "make one at https://modrinth.com/settings/pats with “Create versions”",
                    "publishing to Modrinth needs a token: set `MODRINTH_TOKEN`, or `modrinth_token` in the config file"
                )
            }),
            Self::CurseForge { .. } => credentials.curseforge_upload_token.as_deref().ok_or_else(|| {
                miette!(
                    help = "make one on CurseForge's authors site, under API Tokens; it is not the API key",
                    "publishing to CurseForge needs an upload token: set `CURSEFORGE_UPLOAD_TOKEN`, or `curseforge_upload_token` in the config file"
                )
            }),
            Self::GitHub { .. } => credentials.github_token.as_deref().ok_or_else(|| {
                miette!(
                    help = "it needs to be allowed to write the repository's contents",
                    "publishing to GitHub needs a token: set `GITHUB_TOKEN`, or `github_token` in the config file"
                )
            }),
        }
    }
}

impl FromStr for ServerDestination {
    type Err = DestinationError;

    fn from_str(text: &str) -> std::result::Result<Self, Self::Err> {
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
            pinned_certificate: None,
        }))
    }
}

fn after_tilde(path: &str) -> Option<&str> {
    let rest = path.strip_prefix("/~")?;

    (rest.is_empty() || rest.starts_with('/')).then(|| rest.trim_start_matches('/'))
}

fn decoded(text: &str) -> std::result::Result<String, DestinationError> {
    percent_decode_str(text)
        .decode_utf8()
        .map(Cow::into_owned)
        .map_err(|_| DestinationError::Unknown)
}

impl Display for Destination {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Server(server) => server.fmt(f),
            Self::Release(page) => page.fmt(f),
        }
    }
}

impl Display for ReleasePage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Modrinth { project } => write!(f, "modrinth:{project}"),
            Self::CurseForge { project } => write!(f, "curseforge:{project}"),
            Self::GitHub { owner, repository } => write!(f, "github:{owner}/{repository}"),
        }
    }
}

impl Display for ServerDestination {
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
    if host.contains(':') {
        write!(f, "[{host}]")?;
    } else {
        f.write_str(host)?;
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

        if self.folder.starts_with('/') {
            f.write_str(&self.folder)
        } else {
            write!(f, "/~/{}", self.folder)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> std::result::Result<String, String> {
        text.parse::<Destination>()
            .map(|destination| destination.to_string())
            .map_err(|error| error.to_string())
    }

    #[test]
    fn an_ssh_address_names_a_host_and_a_folder() {
        let Ok(ServerDestination::Ssh(parsed)) = "ssh://deniz@My-Server:2200/srv/mc%20two/".parse()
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
        let Ok(ServerDestination::Ssh(parsed)) = "ssh://host/~/minecraft/smp/".parse() else {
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
        let folder = |text: &str| match text.parse::<ServerDestination>() {
            Ok(ServerDestination::Ftp(ftp)) => ftp.folder,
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

    #[test]
    fn a_github_repository_is_an_owner_and_a_name() {
        assert_eq!(
            read("github:deniz-blue/my.pack").as_deref(),
            Ok("github:deniz-blue/my.pack")
        );
        for text in [
            "github:",
            "github:pack",
            "github:a/b/c",
            "github:a/..",
            "github:token@a/b",
        ] {
            assert!(read(text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_curseforge_project_is_named_by_its_number() {
        assert_eq!(
            read("curseforge:123456").as_deref(),
            Ok("curseforge:123456")
        );
        for text in ["curseforge:", "curseforge:my-pack", "curseforge:-1"] {
            assert!(read(text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_modrinth_project_is_named_after_the_colon() {
        assert_eq!(
            "modrinth:my-pack".parse::<Destination>().ok(),
            Some(Destination::Release(ReleasePage::Modrinth {
                project: "my-pack".to_owned()
            }))
        );
        for text in [
            "modrinth:",
            "modrinth:a/b",
            "modrinth:a b",
            "modrinth://my-pack",
        ] {
            assert!(read(text).is_err(), "{text}");
        }
    }
}
