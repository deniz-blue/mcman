use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use mcman_api::mojang::MojangClient;
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_kdl::KdlNode;
use mcman_model::{
    addons::{
        buildtools::{BuildToolsAddon, ServerSoftware},
        curseforge::CurseForgeAddon,
        download::DownloadAddon,
        fabric::FabricAddon,
        folder::FolderAddon,
        forge::ForgeAddon,
        github::GitHubAddon,
        hangar::HangarAddon,
        install::InstallKind,
        jenkins::JenkinsAddon,
        maven::MavenAddon,
        modrinth::ModrinthAddon,
        neoforge::NeoForgeAddon,
        papermc::PaperMcAddon,
        spigot::SpigotAddon,
        Addon, AddonMeta, AddonSource, OptionalInstall,
    },
    platform::{
        bukkit::BukkitPlatform, bungeecord::BungeeCordPlatform, fabric::FabricPlatform,
        folia::FoliaPlatform, forge::ForgePlatform, minecraft::MinecraftPlatform,
        neoforge::NeoForgePlatform, paper::PaperPlatform, purpur::PurpurPlatform,
        quilt::QuiltPlatform, spigot::SpigotPlatform, velocity::VelocityPlatform, Platform,
    },
};
use mcman_types::Side;
use miette::{miette, Context, IntoDiagnostic, Result};
use serde::{de::DeserializeOwned, Deserialize};

use crate::{
    context::AppContext,
    editing::names_under,
    project::{in_directory, manifest_text},
};

const SERVER_TOML: &str = "server.toml";
const NETWORK_TOML: &str = "network.toml";
const HOTRELOAD_TOML: &str = "hotreload.toml";
const CONFIG_FOLDER: &str = "config";
const FILES_FOLDER: &str = "files";
const SERVER_JAR: &str = "server.jar";
const LATEST: &str = "latest";
const FILLED_IN_EXTENSIONS: [&str; 10] = [
    "properties",
    "txt",
    "yaml",
    "yml",
    "conf",
    "config",
    "toml",
    "json",
    "json5",
    "secret",
];
const BUNGEECORD_JENKINS: &str = "https://ci.md-5.net";
const PURPUR_API: &str = "https://api.purpurmc.org/v2/purpur";

pub(super) fn server_toml_at(path: &Path) -> Option<PathBuf> {
    let file = match path.is_dir() {
        true => path.join(SERVER_TOML),
        false => path.to_owned(),
    };
    let is_named_so = file.file_name().is_some_and(|name| name == SERVER_TOML);

    (is_named_so && file.is_file()).then_some(file)
}

pub(super) fn is_a_network(path: &Path) -> bool {
    path.join(NETWORK_TOML).is_file() || path.file_name().is_some_and(|name| name == NETWORK_TOML)
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Server {
    name: String,
    mc_version: Option<String>,
    jar: Option<toml::Value>,
    variables: BTreeMap<String, String>,
    launcher: toml::Table,
    hooks: toml::Table,
    markdown: Option<toml::Value>,
    options: toml::Table,
    worlds: BTreeMap<String, World>,
    plugins: Vec<Downloadable>,
    mods: Vec<Downloadable>,
    clientsidemods: Vec<ClientSideMod>,
    #[serde(flatten)]
    unknown: toml::Table,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct World {
    datapacks: Vec<Downloadable>,
    download: Option<toml::Value>,
}

#[derive(Deserialize)]
struct ClientSideMod {
    #[serde(flatten)]
    download: Downloadable,
    #[serde(default)]
    optional: bool,
    #[serde(default)]
    desc: String,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Software {
    Vanilla {},
    PaperMC {
        project: String,
        build: Option<String>,
    },
    Purpur {
        build: Option<String>,
    },
    Fabric {
        loader: Option<String>,
        installer: Option<String>,
    },
    Quilt {
        loader: Option<String>,
    },
    NeoForge {
        loader: Option<String>,
    },
    Forge {
        loader: Option<String>,
    },
    BuildTools {
        software: Option<String>,
        #[serde(default)]
        args: Vec<String>,
    },
    Paper {},
    Velocity {},
    Waterfall {},
    BungeeCord {},
}

#[derive(Clone, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Downloadable {
    Url {
        url: String,
        filename: Option<String>,
    },
    #[serde(alias = "mr")]
    Modrinth {
        id: String,
        version: Option<String>,
    },
    #[serde(alias = "cr")]
    CurseRinth {
        id: String,
        version: Option<String>,
    },
    #[serde(alias = "cf")]
    CurseForge {
        id: String,
        version: Option<String>,
    },
    Spigot {
        id: String,
        version: Option<String>,
    },
    Hangar {
        id: String,
        version: Option<String>,
    },
    #[serde(rename = "ghrel")]
    GithubRelease {
        repo: String,
        tag: String,
        asset: String,
    },
    Jenkins {
        url: String,
        job: String,
        build: Option<String>,
        artifact: Option<String>,
    },
    Maven {
        url: String,
        group: String,
        artifact: String,
        version: Option<String>,
        filename: Option<String>,
    },
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Network {
    name: String,
    proxy: Option<String>,
    proxy_groups: Vec<String>,
    port: Option<u16>,
    servers: BTreeMap<String, NetworkServer>,
    variables: BTreeMap<String, String>,
    groups: BTreeMap<String, Group>,
    hooks: toml::Table,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct NetworkServer {
    port: Option<u16>,
    ip_address: Option<String>,
    groups: Vec<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Group {
    plugins: Vec<Downloadable>,
    mods: Vec<Downloadable>,
}

pub(super) struct OldServer {
    pub manifest: String,
    pub files: Vec<(RelativePath, Vec<u8>)>,
    pub not_carried: Vec<String>,
    pub filled_in: Vec<String>,
}

fn read_toml<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let unreadable = || format!("could not read `{}`", path.display());
    let text = std::fs::read_to_string(path)
        .into_diagnostic()
        .wrap_err_with(unreadable)?;

    toml::from_str(&text)
        .into_diagnostic()
        .wrap_err_with(unreadable)
}

struct Old {
    folder: PathBuf,
    server: Server,
    network: Option<(PathBuf, Network)>,
}

impl Old {
    fn read(server_toml: &Path) -> Result<Self> {
        let server_toml = std::path::absolute(server_toml).into_diagnostic()?;
        let folder = server_toml.parent().unwrap_or(Path::new("/")).to_owned();
        let server = read_toml(&server_toml)?;
        let network = folder
            .ancestors()
            .find(|above| above.join(NETWORK_TOML).is_file())
            .map(|above| {
                Ok::<_, miette::Report>((above.to_owned(), read_toml(&above.join(NETWORK_TOML))?))
            })
            .transpose()?;

        Ok(Self {
            folder,
            server,
            network,
        })
    }

    fn group_names(&self) -> Vec<&str> {
        let Some((_, network)) = &self.network else {
            return Vec::new();
        };
        let mut names = vec!["global"];
        if self.server.name == network.proxy.as_deref().unwrap_or("proxy") {
            names.extend(network.proxy_groups.iter().map(String::as_str));
        }
        let entry = network.servers.get(&self.server.name);
        names.extend(
            entry
                .into_iter()
                .flat_map(|entry| &entry.groups)
                .map(String::as_str),
        );

        names
    }

    fn with_groups(
        &self,
        own: &[Downloadable],
        of_group: fn(&Group) -> &[Downloadable],
    ) -> Vec<Downloadable> {
        let groups = self.network.as_ref().map(|(_, network)| &network.groups);
        let inherited = self
            .group_names()
            .into_iter()
            .filter_map(|name| groups?.get(name))
            .flat_map(of_group);

        own.iter().chain(inherited).cloned().collect()
    }

    fn value_of(&self, name: &str) -> Option<String> {
        let server = &self.server;
        let network = self.network.as_ref().map(|(_, network)| network);
        let in_network = network.and_then(|network| network.servers.get(&server.name));
        let address_of = |server: &NetworkServer| {
            let ip = server.ip_address.as_deref().unwrap_or("127.0.0.1");

            format!("{ip}:{}", server.port.unwrap_or_default())
        };

        match name {
            "SERVER_NAME" => Some(server.name.clone()),
            "SERVER_VERSION" | "mcver" | "mcversion" => Some(self.minecraft().to_owned()),
            "SERVER_PORT" if in_network.is_some() => in_network?.port.map(|port| port.to_string()),
            "SERVER_IP" if in_network.is_some() => in_network?.ip_address.clone(),
            "PLUGIN_COUNT" => Some(server.plugins.len().to_string()),
            "MOD_COUNT" => Some(server.mods.len().to_string()),
            "WORLD_COUNT" => Some(server.worlds.len().to_string()),
            "CLIENTSIDE_MOD_COUNT" => Some(server.clientsidemods.len().to_string()),
            "NETWORK_NAME" => Some(network?.name.clone()),
            "NETWORK_PORT" => network?.port.map(|port| port.to_string()),
            "NETWORK_SERVERS_COUNT" => Some(network?.servers.len().to_string()),
            "NETWORK_VELOCITY_SERVERS" => Some(
                network?
                    .servers
                    .iter()
                    .map(|(name, server)| format!("\n{name} = \"{}\"", address_of(server)))
                    .collect::<String>()
                    .trim_start()
                    .to_owned(),
            ),
            "NETWORK_BUNGEECORD_SERVERS" => {
                let motd = self.value_of("MOTD");
                let motd = motd.as_deref().unwrap_or("a mcman-powered server");
                let servers: String = network?
                    .servers
                    .iter()
                    .map(|(name, server)| {
                        format!(
                            "\n  {name}:\n    motd: {motd}\n    address: {}\n    restricted: false",
                            address_of(server)
                        )
                    })
                    .collect();

                Some(format!("servers:{servers}"))
            }
            name => match name.strip_prefix("NW_") {
                Some(rest) => match rest.strip_prefix("SERVER_") {
                    Some(rest) => {
                        let (server, wanted) = rest.rsplit_once('_')?;
                        let server = network?.servers.get(server)?;

                        match wanted.to_lowercase().as_str() {
                            "ip" => Some(
                                server
                                    .ip_address
                                    .clone()
                                    .unwrap_or_else(|| "127.0.0.1".to_owned()),
                            ),
                            "port" => server.port.map(|port| port.to_string()),
                            "address" => Some(address_of(server)),
                            _ => None,
                        }
                    }
                    None => network?.variables.get(rest).cloned(),
                },
                None => server.variables.get(name).cloned(),
            },
        }
    }

    fn minecraft(&self) -> &str {
        self.server.mc_version.as_deref().unwrap_or(LATEST)
    }

    fn pinned_minecraft(&self) -> Option<String> {
        pinned(Some(self.minecraft()))
    }

    fn written(&self, text: &str) -> String {
        Filled::of(text, |name| self.value_of(name)).text
    }
}

fn pinned(version: Option<&str>) -> Option<String> {
    version
        .filter(|version| !version.is_empty() && *version != LATEST)
        .map(str::to_owned)
}

struct Filled {
    text: String,
    filled: BTreeSet<String>,
    left: BTreeSet<String>,
}

impl Filled {
    fn of(text: &str, value_of: impl Fn(&str) -> Option<String>) -> Self {
        let is_word = |name: &str| {
            !name.is_empty()
                && name
                    .chars()
                    .all(|letter| letter.is_alphanumeric() || letter == '_')
        };
        let mut result = Self {
            text: String::new(),
            filled: BTreeSet::new(),
            left: BTreeSet::new(),
        };
        let mut rest = text;

        while let Some(start) = rest.find("${") {
            let (before, from_dollar) = rest.split_at(start);
            result.text.push_str(before);
            let inside = &from_dollar[2..];
            let name = inside.find('}').map(|end| &inside[..end]);
            let value = name.filter(|name| is_word(name)).and_then(&value_of);

            match (name, value) {
                (Some(name), Some(value)) => {
                    result.filled.insert(name.to_owned());
                    result.text.push_str(&value);
                    rest = &inside[name.len() + 1..];
                }
                (name, _) => {
                    let asked = name.and_then(|name| name.split(':').next());
                    if let Some(asked) = asked.filter(|asked| is_word(asked)) {
                        result.left.insert(asked.to_owned());
                    }
                    result.text.push_str("${");
                    rest = inside;
                }
            }
        }
        result.text.push_str(rest);

        result
    }
}

fn named_like(asset: &str) -> Option<String> {
    match asset {
        "" | "first" | "any" => None,
        name if name.ends_with(".jar") || name.contains('*') => Some(name.to_owned()),
        name => Some(format!("*{name}*")),
    }
}

fn source_of(
    old: &Old,
    download: &Downloadable,
    not_carried: &mut Vec<String>,
) -> Result<AddonSource> {
    let written = |text: &str| old.written(text);
    let version_of = |version: &Option<String>| pinned(version.as_deref()).map(|v| written(&v));

    Ok(match download {
        Downloadable::Url { url, filename } => {
            let url = written(url);
            let path = match filename {
                Some(name) => RelativePath::parse(&written(name)).into_diagnostic()?,
                None => DownloadAddon::file_name_of(&url)
                    .ok_or_else(|| miette!("`{url}` does not end in a file name"))?,
            };

            AddonSource::Download(DownloadAddon {
                url,
                path,
                checksums: None,
                size: None,
            })
        }
        Downloadable::Modrinth { id, version } => AddonSource::Modrinth(ModrinthAddon {
            id: written(id),
            version: version_of(version),
            loader: None,
            files: Vec::new(),
        }),
        Downloadable::CurseRinth { id, version } | Downloadable::CurseForge { id, version } => {
            let file = version_of(version);
            let is_a_file_number = |file: &String| file.parse::<u64>().is_ok();
            if let Some(other) = file.as_ref().filter(|file| !is_a_file_number(file)) {
                not_carried.push(format!(
                    "version `{other}` of `{id}`: CurseForge versions are file numbers, so it takes the latest"
                ));
            }

            AddonSource::CurseForge(CurseForgeAddon {
                project: written(id),
                version: file.filter(is_a_file_number),
            })
        }
        Downloadable::Spigot { id, version } => AddonSource::Spigot(SpigotAddon {
            resource: written(id),
            version: version_of(version),
        }),
        Downloadable::Hangar { id, version } => AddonSource::Hangar(HangarAddon {
            project: written(id)
                .rsplit('/')
                .next()
                .unwrap_or_default()
                .to_owned(),
            version: version_of(version),
        }),
        Downloadable::GithubRelease { repo, tag, asset } => {
            let asset = ["${version}", "${tag}", "${release}"]
                .into_iter()
                .fold(asset.clone(), |asset, placeholder| {
                    asset.replace(placeholder, "*")
                });

            AddonSource::GitHub(GitHubAddon {
                repository: written(repo),
                tag: pinned(Some(tag)).map(|tag| written(&tag)),
                asset: named_like(&written(&asset)),
            })
        }
        Downloadable::Jenkins {
            url,
            job,
            build,
            artifact,
        } => AddonSource::Jenkins(JenkinsAddon {
            url: written(url),
            job: written(job),
            build: version_of(build),
            artifact: named_like(&written(artifact.as_deref().unwrap_or("first"))),
        }),
        Downloadable::Maven {
            url,
            group,
            artifact,
            version,
            filename,
        } => {
            let template = filename
                .as_deref()
                .filter(|name| !["artifact", "${artifact}-${version}"].contains(name));
            let classifier = template.and_then(|name| {
                name.strip_prefix("${artifact}-${version}-")
                    .map(|rest| rest.trim_end_matches(".jar").to_owned())
            });
            if let Some(name) = template.filter(|_| classifier.is_none()) {
                not_carried.push(format!(
                    "file name `{name}` of the Maven artifact `{artifact}`: it takes the usual jar"
                ));
            }

            AddonSource::Maven(MavenAddon {
                group: written(group),
                artifact: written(artifact),
                repository: Some(written(url)),
                version: version_of(version),
                classifier,
                extension: None,
            })
        }
    })
}

struct Jar {
    platform: Platform,
    uses: Vec<AddonSource>,
}

async fn jar_of(ctx: &AppContext, old: &Old, not_carried: &mut Vec<String>) -> Result<Jar> {
    let Some(written) = &old.server.jar else {
        return vanilla(ctx, old).await;
    };
    let Ok(software) = Software::deserialize(written.clone()) else {
        let download = Downloadable::deserialize(written.clone())
            .into_diagnostic()
            .wrap_err("could not read `[jar]`")?;
        let platform = Platform::Bukkit(BukkitPlatform { build: None });

        return Ok(Jar {
            platform,
            uses: vec![source_of(old, &download, not_carried)?],
        });
    };
    let papermc = |project: &str, build: Option<&str>| {
        AddonSource::PaperMc(PaperMcAddon {
            project: project.to_owned(),
            version: None,
            build: pinned(build),
            channel: None,
        })
    };
    let mut no_installer = |server: &str| {
        not_carried.push(format!(
            "the server jar: mcman can't install a {server} server"
        ));
    };

    Ok(match software {
        Software::Vanilla {} => return vanilla(ctx, old).await,
        Software::PaperMC { project, build } => Jar {
            platform: match project.as_str() {
                "velocity" => Platform::Velocity(VelocityPlatform {
                    version: None,
                    build: None,
                }),
                "waterfall" => Platform::BungeeCord(BungeeCordPlatform {
                    version: None,
                    build: None,
                }),
                "folia" => Platform::Folia(FoliaPlatform { build: None }),
                _ => Platform::Paper(PaperPlatform { build: None }),
            },
            uses: vec![papermc(&project, build.as_deref())],
        },
        Software::Paper {} => Jar {
            platform: Platform::Paper(PaperPlatform { build: None }),
            uses: vec![papermc("paper", None)],
        },
        Software::Velocity {} => Jar {
            platform: Platform::Velocity(VelocityPlatform {
                version: None,
                build: None,
            }),
            uses: vec![papermc("velocity", None)],
        },
        Software::Waterfall {} => Jar {
            platform: Platform::BungeeCord(BungeeCordPlatform {
                version: None,
                build: None,
            }),
            uses: vec![papermc("waterfall", None)],
        },
        Software::BungeeCord {} => Jar {
            platform: Platform::BungeeCord(BungeeCordPlatform {
                version: None,
                build: None,
            }),
            uses: vec![AddonSource::Jenkins(JenkinsAddon {
                url: BUNGEECORD_JENKINS.to_owned(),
                job: "BungeeCord".to_owned(),
                build: None,
                artifact: Some("BungeeCord.jar".to_owned()),
            })],
        },
        Software::Purpur { build } => Jar {
            platform: Platform::Purpur(PurpurPlatform { build: None }),
            uses: vec![purpur(ctx, old, build.as_deref()).await?],
        },
        Software::BuildTools { software, args } => {
            if !args.is_empty() {
                not_carried.push(format!("BuildTools arguments: {}", args.join(" ")));
            }
            let software = software.unwrap_or_else(|| "spigot".to_owned());
            let software: ServerSoftware = software.parse().into_diagnostic()?;

            Jar {
                platform: match software.name() {
                    "craftbukkit" => Platform::Bukkit(BukkitPlatform { build: None }),
                    _ => Platform::Spigot(SpigotPlatform { build: None }),
                },
                uses: vec![AddonSource::BuildTools(BuildToolsAddon {
                    software,
                    version: None,
                    build: None,
                })],
            }
        }
        Software::Fabric { loader, installer } => Jar {
            platform: Platform::Fabric(FabricPlatform {
                loader: pinned(loader.as_deref()),
            }),
            uses: vec![AddonSource::Fabric(FabricAddon {
                install: InstallKind::Server,
                loader: None,
                installer: pinned(installer.as_deref()),
            })],
        },
        Software::Quilt { loader } => {
            no_installer("Quilt");

            Jar {
                platform: Platform::Quilt(QuiltPlatform {
                    loader: pinned(loader.as_deref()),
                }),
                uses: Vec::new(),
            }
        }
        Software::NeoForge { loader } => Jar {
            platform: Platform::NeoForge(NeoForgePlatform {
                loader: pinned(loader.as_deref()),
            }),
            uses: vec![AddonSource::NeoForge(NeoForgeAddon {
                install: InstallKind::Server,
                version: None,
            })],
        },
        Software::Forge { loader } => Jar {
            platform: Platform::Forge(ForgePlatform {
                loader: pinned(loader.as_deref()),
            }),
            uses: vec![AddonSource::Forge(ForgeAddon {
                install: InstallKind::Server,
                version: None,
            })],
        },
    })
}

async fn vanilla(ctx: &AppContext, old: &Old) -> Result<Jar> {
    let mojang = MojangClient::new(ctx.http.clone());
    let manifest = mojang.version_manifest().await?;
    let wanted = old
        .pinned_minecraft()
        .unwrap_or_else(|| manifest.latest.release.clone());
    let version = manifest
        .find(&wanted)
        .ok_or_else(|| miette!("there is no Minecraft {wanted}"))?;
    let server = mojang
        .version_details(version)
        .await?
        .downloads
        .server
        .ok_or_else(|| miette!("Minecraft {wanted} has no server jar"))?;

    Ok(Jar {
        platform: Platform::Minecraft(MinecraftPlatform { version: None }),
        uses: vec![AddonSource::Download(DownloadAddon {
            url: server.url,
            path: RelativePath::parse(SERVER_JAR).into_diagnostic()?,
            checksums: Some(
                Checksums::new(ChecksumAlgorithm::Sha1, server.sha1).into_diagnostic()?,
            ),
            size: Some(server.size),
        })],
    })
}

#[derive(Deserialize)]
struct PurpurVersion {
    builds: PurpurBuilds,
}

#[derive(Deserialize)]
struct PurpurBuilds {
    latest: String,
}

async fn purpur(ctx: &AppContext, old: &Old, build: Option<&str>) -> Result<AddonSource> {
    let minecraft = old.pinned_minecraft().ok_or_else(|| {
        miette!("a Purpur server needs `mc_version` to be a version, not `latest`")
    })?;
    let build = match pinned(build) {
        Some(build) => build,
        None => {
            let bytes = ctx
                .http
                .get(format!("{PURPUR_API}/{minecraft}"))
                .send()
                .await
                .into_diagnostic()?
                .error_for_status()
                .into_diagnostic()?
                .bytes()
                .await
                .into_diagnostic()?;
            let version: PurpurVersion = serde_json::from_slice(&bytes).into_diagnostic()?;

            version.builds.latest
        }
    };

    Ok(AddonSource::Download(DownloadAddon {
        url: format!("{PURPUR_API}/{minecraft}/{build}/download"),
        path: RelativePath::parse(SERVER_JAR).into_diagnostic()?,
        checksums: None,
        size: None,
    }))
}

fn use_of(source: AddonSource, meta: AddonMeta) -> KdlNode {
    mcman_kdl::KdlWrite::to_kdl(&Addon { source, meta }, "use")
}

fn uses_of(
    old: &Old,
    downloads: &[Downloadable],
    not_carried: &mut Vec<String>,
) -> Result<Vec<KdlNode>> {
    downloads
        .iter()
        .map(|download| {
            let source = source_of(old, download, not_carried)?;

            Ok(use_of(source, AddonMeta::default()))
        })
        .collect()
}

fn config_files(old: &Old) -> Result<BTreeMap<String, PathBuf>> {
    let mut folders = Vec::new();
    if let Some((network_folder, _)) = &old.network {
        folders.extend(
            old.group_names()
                .into_iter()
                .map(|group| network_folder.join("groups").join(group)),
        );
    }
    folders.push(old.folder.clone());

    let mut files = BTreeMap::new();
    for folder in folders {
        for name in names_under(&folder, CONFIG_FOLDER)? {
            let inside = name
                .strip_prefix(CONFIG_FOLDER)
                .and_then(|name| name.strip_prefix('/'))
                .unwrap_or(&name)
                .to_owned();
            files.insert(inside, folder.join(name));
        }
    }

    Ok(files)
}

fn not_carried_settings(old: &Old) -> Vec<String> {
    let server = &old.server;
    let mut listed = Vec::new();

    listed.extend(
        server
            .launcher
            .iter()
            .map(|(key, value)| format!("launcher setting {key} = {value}")),
    );
    listed.extend(server.hooks.keys().map(|name| format!("hook `{name}`")));
    listed.extend(
        server
            .options
            .iter()
            .filter(|(key, _)| *key != "bootstrap_exts")
            .map(|(key, value)| format!("option {key} = {value}")),
    );
    if let Some(markdown) = &server.markdown {
        listed.push(format!("markdown rendering: {markdown}"));
    }
    if old.folder.join(HOTRELOAD_TOML).is_file() {
        listed.push(HOTRELOAD_TOML.to_owned());
    }
    for (name, world) in &server.worlds {
        let zip = old.folder.join("worlds").join(format!("{name}.zip"));
        if world.download.is_some() || zip.is_file() {
            listed.push(format!(
                "the world `{name}`: mcman does not download or unpack worlds"
            ));
        }
    }
    listed.extend(server.unknown.keys().map(|key| format!("`{key}`")));
    if let Some((_, network)) = &old.network {
        listed.push(format!(
            "the network `{}`: mcman has none, so each server is converted by itself, with what its groups give it",
            network.name
        ));
        listed.extend(
            network
                .hooks
                .keys()
                .map(|name| format!("network hook `{name}`")),
        );
    }

    listed
}

impl OldServer {
    pub(super) async fn read(ctx: &AppContext, server_toml: &Path) -> Result<Self> {
        let old = Old::read(server_toml)?;
        let mut not_carried = not_carried_settings(&old);

        let jar = jar_of(ctx, &old, &mut not_carried).await?;
        let mut platforms = vec![Platform::Minecraft(MinecraftPlatform {
            version: old.pinned_minecraft(),
        })];
        if !matches!(jar.platform, Platform::Minecraft(_)) {
            platforms.push(jar.platform);
        }

        let mut meta = KdlNode::new("meta");
        if !old.server.name.is_empty() {
            meta.push(("name", old.server.name.as_str()));
        }
        let server_side = AddonMeta {
            side: Some(Side::Server),
            ..AddonMeta::default()
        };
        let jar_uses = jar
            .uses
            .into_iter()
            .map(|source| use_of(source, server_side.clone()))
            .collect();

        let mods = old.with_groups(&old.server.mods, |group| &group.mods);
        let mut mods = uses_of(&old, &mods, &mut not_carried)?;
        for client_mod in &old.server.clientsidemods {
            let source = source_of(&old, &client_mod.download, &mut not_carried)?;
            let optional = client_mod.optional.then(|| OptionalInstall {
                on_by_default: false,
                description: Some(client_mod.desc.clone()).filter(|text| !text.is_empty()),
            });
            mods.push(use_of(
                source,
                AddonMeta {
                    side: Some(Side::Client),
                    optional,
                    ..AddonMeta::default()
                },
            ));
        }
        let plugins = old.with_groups(&old.server.plugins, |group| &group.plugins);
        let plugins = uses_of(&old, &plugins, &mut not_carried)?;

        let mut sections = vec![
            vec![meta],
            platforms
                .iter()
                .map(|platform| mcman_kdl::KdlWrite::to_kdl(platform, "platform"))
                .collect(),
            jar_uses,
        ];
        for (folder, uses) in [("mods", mods), ("plugins", plugins)] {
            if !uses.is_empty() {
                sections.push(in_directory(folder, false, uses));
            }
        }
        for (name, world) in &old.server.worlds {
            if !world.datapacks.is_empty() {
                let uses = uses_of(&old, &world.datapacks, &mut not_carried)?;
                sections.push(in_directory(&format!("{name}/datapacks"), false, uses));
            }
        }

        let bootstrapped: Vec<&str> = old
            .server
            .options
            .get("bootstrap_exts")
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(toml::Value::as_str)
            .chain(FILLED_IN_EXTENSIONS)
            .collect();
        let mut files = Vec::new();
        let mut filled_in = Vec::new();
        for (inside, path) in config_files(&old)? {
            let mut bytes = std::fs::read(&path)
                .into_diagnostic()
                .wrap_err_with(|| format!("could not read `{}`", path.display()))?;
            let is_filled = path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| bootstrapped.contains(&extension));
            if let Some(text) = std::str::from_utf8(&bytes).ok().filter(|_| is_filled) {
                let result = Filled::of(text, |name| old.value_of(name));
                let listed =
                    |names: &BTreeSet<String>| names.iter().cloned().collect::<Vec<_>>().join(", ");
                if !result.filled.is_empty() {
                    filled_in.push(format!("{inside}: {}", listed(&result.filled)));
                }
                if !result.left.is_empty() {
                    not_carried.push(format!(
                        "variables left as written in {inside}: {}",
                        listed(&result.left)
                    ));
                }
                bytes = result.text.into_bytes();
            }
            let destination = format!("{FILES_FOLDER}/{inside}");
            files.push((RelativePath::parse(&destination).into_diagnostic()?, bytes));
        }
        if !files.is_empty() {
            let source = AddonSource::Folder(FolderAddon {
                from: format!("./{FILES_FOLDER}").into(),
            });
            let replaces_changed_files = AddonMeta {
                overwrite: Some(true),
                ..AddonMeta::default()
            };
            sections.push(vec![use_of(source, replaces_changed_files)]);
        }

        let mut target = KdlNode::new("target");
        target.push("server");
        target.push(("path", "./server"));
        target.push(("type", "server"));
        sections.push(vec![target]);

        Ok(Self {
            manifest: manifest_text(sections),
            files,
            not_carried,
            filled_in,
        })
    }
}
