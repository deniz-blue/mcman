use mcman_model::addons::github::RepositoryName;
use std::path::Path;

use url::Url;

use crate::source_kind::SourceKind;
use mcman_resolve::addon::spigot::resource_id;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    Modrinth {
        project: String,
        version: Option<String>,
    },
    CurseForge {
        slug: String,
        file: Option<String>,
    },
    Hangar {
        project: String,
        version: Option<String>,
    },
    Spigot {
        resource: String,
        version: Option<String>,
    },
    GitHub {
        repository: RepositoryName,
        tag: Option<String>,
        asset: Option<String>,
    },
    Maven {
        group: String,
        artifact: String,
        repository: Option<String>,
    },
    Url(String),
    Path(String),
}

const SITES_WRITTEN_WITHOUT_A_SCHEME: [&str; 5] = [
    "modrinth.com/",
    "curseforge.com/",
    "github.com/",
    "hangar.papermc.io/",
    "spigotmc.org/",
];

fn is_a_known_site(text: &str) -> bool {
    let bare = text.strip_prefix("www.").unwrap_or(text);

    SITES_WRITTEN_WITHOUT_A_SCHEME
        .iter()
        .any(|site| bare.starts_with(site))
}

const MAVEN_CENTRAL_HOSTS: [&str; 2] = ["repo1.maven.org", "repo.maven.apache.org"];

impl Link {
    pub fn read(text: &str) -> Option<Link> {
        let text = text.trim();

        if ["./", "../", "/", "~/"]
            .iter()
            .any(|start| text.starts_with(start))
        {
            return Some(Link::Path(text.to_owned()));
        }
        let after_scheme = text
            .strip_prefix("https://")
            .or_else(|| text.strip_prefix("http://"));
        let has_scheme = after_scheme.is_some();
        let rest = after_scheme.or_else(|| is_a_known_site(text).then_some(text))?;
        if text.contains(char::is_whitespace) {
            return None;
        }
        let (rest, query) = rest.split_once('?').unwrap_or((rest, ""));
        let rest = rest.split('#').next().unwrap_or_default();
        let mut parts = rest.split('/').filter(|part| !part.is_empty());
        let host = parts.next()?;
        let host = host.strip_prefix("www.").unwrap_or(host);
        let path: Vec<&str> = parts.collect();

        of_spigot(host, &path, query)
            .or_else(|| of_site(host, &path))
            .or_else(|| {
                let has_path = host.contains('.') || host.contains(':');

                (has_scheme && has_path && !path.is_empty()).then(|| Link::Url(text.to_owned()))
            })
    }

    pub fn address(&self) -> Option<String> {
        match self {
            Self::Modrinth { project, version } => {
                let page = format!("https://modrinth.com/project/{project}");

                Some(match version {
                    Some(version) => format!("{page}/version/{version}"),
                    None => page,
                })
            }
            Self::GitHub {
                repository, tag, ..
            } => {
                let page = format!("https://github.com/{repository}");

                Some(match tag {
                    Some(tag) => format!("{page}/releases/tag/{tag}"),
                    None => page,
                })
            }
            _ => None,
        }
    }

    pub fn page(&self) -> Option<Url> {
        Url::parse(&self.address()?).ok()
    }

    pub fn source(&self, root: &Path) -> SourceKind {
        match self {
            Self::Modrinth { .. } => SourceKind::Modrinth,
            Self::CurseForge { .. } => SourceKind::CurseForge,
            Self::Hangar { .. } => SourceKind::Hangar,
            Self::Spigot { .. } => SourceKind::Spigot,
            Self::GitHub { .. } => SourceKind::GitHub,
            Self::Maven { .. } => SourceKind::Maven,
            Self::Url(_) => SourceKind::Url,
            Self::Path(path) if root.join(path).is_dir() => SourceKind::Folder,
            Self::Path(_) => SourceKind::File,
        }
    }
}

fn of_spigot(host: &str, path: &[&str], query: &str) -> Option<Link> {
    let ("spigotmc.org", ["resources", page, ..]) = (host, path) else {
        return None;
    };
    let resource = resource_id(page)?.to_string();
    let version = query
        .split(['&', '#'])
        .find_map(|pair| pair.strip_prefix("version="))
        .filter(|version| version.parse::<u64>().is_ok())
        .map(str::to_owned);

    Some(Link::Spigot { resource, version })
}

fn of_site(host: &str, path: &[&str]) -> Option<Link> {
    let copy = |text: &&str| (*text).to_owned();

    match (host, path) {
        (
            "modrinth.com",
            ["mod" | "plugin" | "resourcepack" | "shader" | "datapack" | "modpack" | "project", project, rest @ ..],
        ) => Some(Link::Modrinth {
            project: copy(project),
            version: match rest {
                ["version", version] => Some(copy(version)),
                _ => None,
            },
        }),
        ("curseforge.com", ["minecraft", _, slug, rest @ ..]) => Some(Link::CurseForge {
            slug: copy(slug),
            file: match rest {
                ["files" | "download", file] if file.parse::<u64>().is_ok() => Some(copy(file)),
                _ => None,
            },
        }),
        ("hangar.papermc.io", [_, project, rest @ ..]) => Some(Link::Hangar {
            project: copy(project),
            version: match rest {
                ["versions", version, ..] => Some(copy(version)),
                _ => None,
            },
        }),
        ("github.com", [owner, repository, rest @ ..]) => {
            let (tag, asset) = match rest {
                ["releases", "tag", tag] => (Some(copy(tag)), None),
                ["releases", "download", tag, asset] => (Some(copy(tag)), Some(copy(asset))),
                [] | ["releases", ..] => (None, None),
                _ => return None,
            };

            Some(Link::GitHub {
                repository: format!("{owner}/{}", repository.trim_end_matches(".git"))
                    .parse()
                    .ok()?,
                tag,
                asset,
            })
        }
        ("central.sonatype.com" | "mvnrepository.com", ["artifact", group, artifact, ..]) => {
            Some(Link::Maven {
                group: copy(group),
                artifact: copy(artifact),
                repository: None,
            })
        }
        (_, [path @ .., "maven-metadata.xml"]) => of_metadata(host, path),
        _ => None,
    }
}

fn of_metadata(host: &str, path: &[&str]) -> Option<Link> {
    let (artifact, path) = path.split_last()?;
    let central = MAVEN_CENTRAL_HOSTS.contains(&host) && path.first() == Some(&"maven2");
    let group = if central {
        path.get(1..)?
    } else {
        let top_level = path
            .iter()
            .position(|part| ["com", "org", "net", "io", "me", "dev", "de"].contains(part))?;
        path.get(top_level..)?
    };
    let repository = (!central).then(|| {
        let folder = &path[..path.len() - group.len()];

        format!("https://{}", [&[host], folder].concat().join("/"))
    });

    (!group.is_empty()).then(|| Link::Maven {
        group: group.join("."),
        artifact: (*artifact).to_owned(),
        repository,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> String {
        text.to_owned()
    }

    fn repository_name(text: &str) -> RepositoryName {
        text.parse().expect("a repository")
    }

    #[test]
    fn a_github_link_github_could_not_have_is_a_plain_address() {
        let address = "https://github.com/my%20org/tool";

        assert_eq!(Link::read(address), Some(Link::Url(text(address))));
    }

    #[test]
    fn project_pages_name_their_source() {
        assert_eq!(
            Link::read("https://modrinth.com/mod/sodium/version/mc1.21-0.6.0"),
            Some(Link::Modrinth {
                project: text("sodium"),
                version: Some(text("mc1.21-0.6.0")),
            })
        );
        assert_eq!(
            Link::read("https://www.curseforge.com/minecraft/mc-mods/jei/files/5846880?x=1"),
            Some(Link::CurseForge {
                slug: text("jei"),
                file: Some(text("5846880")),
            })
        );
        assert_eq!(
            Link::read("https://hangar.papermc.io/ViaVersion/ViaVersion"),
            Some(Link::Hangar {
                project: text("ViaVersion"),
                version: None,
            })
        );
        assert_eq!(
            Link::read("https://www.spigotmc.org/resources/placeholderapi.6245/"),
            Some(Link::Spigot {
                resource: text("6245"),
                version: None,
            })
        );
        assert_eq!(
            Link::read("spigotmc.org/resources/6245/download?version=644618"),
            Some(Link::Spigot {
                resource: text("6245"),
                version: Some(text("644618")),
            })
        );
        assert_eq!(
            Link::read("https://github.com/a/b.git"),
            Some(Link::GitHub {
                repository: repository_name("a/b"),
                tag: None,
                asset: None,
            })
        );
        assert_eq!(
            Link::read("https://github.com/a/b/releases/download/v1/b-1.jar"),
            Some(Link::GitHub {
                repository: repository_name("a/b"),
                tag: Some(text("v1")),
                asset: Some(text("b-1.jar")),
            })
        );
    }

    #[test]
    fn an_address_reads_back_as_the_same_link() {
        let sodium = Link::Modrinth {
            project: text("sodium"),
            version: Some(text("SMxNOGZ6")),
        };
        let repository = Link::GitHub {
            repository: repository_name("a/b"),
            tag: Some(text("v1")),
            asset: None,
        };

        for link in [sodium, repository] {
            assert_eq!(link.address().as_deref().and_then(Link::read), Some(link));
        }
    }

    #[test]
    fn a_project_site_is_known_without_its_scheme() {
        assert_eq!(
            Link::read("modrinth.com/mod/create"),
            Link::read("https://modrinth.com/mod/create")
        );
        assert_eq!(
            Link::read("www.github.com/a/b"),
            Link::read("https://github.com/a/b")
        );
        assert_eq!(Link::read("example.com/a.jar"), None);
        assert_eq!(Link::read("github.com/a/b/issues"), None);
    }

    #[test]
    fn maven_repositories_name_their_coordinate() {
        assert_eq!(
            Link::read("https://repo1.maven.org/maven2/org/xerial/sqlite-jdbc/maven-metadata.xml"),
            Some(Link::Maven {
                group: text("org.xerial"),
                artifact: text("sqlite-jdbc"),
                repository: None,
            })
        );
        assert_eq!(
            Link::read("https://repo.papermc.io/repository/maven-public/io/papermc/paper/paper-api/maven-metadata.xml"),
            Some(Link::Maven {
                group: text("io.papermc.paper"),
                artifact: text("paper-api"),
                repository: Some(text("https://repo.papermc.io/repository/maven-public")),
            })
        );
    }

    #[test]
    fn other_links_and_paths_are_told_apart_from_words() {
        assert_eq!(
            Link::read("https://example.com/a.jar"),
            Some(Link::Url(text("https://example.com/a.jar")))
        );
        assert_eq!(Link::read("./files"), Some(Link::Path(text("./files"))));
        assert_eq!(Link::read("sodium"), None);
        assert_eq!(Link::read("https://git"), None);
    }
}
