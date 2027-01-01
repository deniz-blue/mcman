use std::fmt::Display;

use mcman_api::ApiError;
use mcman_io::{
    checksum::{ChecksumMismatch, ChecksumsError},
    fs::FsError,
    location::LocationError,
    relative_path::RelativePathError,
};
use mcman_model::addons::{channel::Channel, github::InvalidRepositoryName};
use mcman_modpack::{
    curseforge::CurseForgePackError, mrpack::MrpackError, packweave::PackweaveError,
    packwiz::PackwizError,
};
use mcman_store::StoreError;
use miette::{Diagnostic, SourceSpan};
use thiserror::Error;

use crate::{git::GitError, package_cache::download::StoreDownloadError};

#[derive(Debug, Error, Diagnostic)]
pub enum ResolveError {
    #[error("could not resolve `{declaration}`")]
    #[diagnostic(code(mcman::resolve))]
    Provider {
        declaration: String,
        #[label("declared here")]
        at: SourceSpan,
        #[source]
        #[diagnostic_source]
        source: ProviderError,
    },

    #[error("`{declaration}` does not match the lockfile, and `--locked` was given")]
    #[diagnostic(
        code(mcman::not_locked),
        help("Run `mcman update` to lock it, or build without `--locked`.")
    )]
    NotLocked {
        declaration: String,
        #[label("declared here")]
        at: SourceSpan,
    },
}

impl ResolveError {
    pub fn provider(declaration: &impl Display, at: SourceSpan, source: ProviderError) -> Self {
        Self::Provider {
            declaration: declaration.to_string(),
            at,
            source,
        }
    }

    pub fn not_locked(declaration: &impl Display, at: SourceSpan) -> Self {
        Self::NotLocked {
            declaration: declaration.to_string(),
            at,
        }
    }
}

#[derive(Debug, Error, Diagnostic)]
pub enum ProviderError {
    #[error("a platform is needed to pick a compatible version")]
    #[diagnostic(
        code(mcman::platform_required),
        help("Declare `platform minecraft version=\"…\"` and the server's platform in this group or one above it.")
    )]
    PlatformRequired,

    #[error("`{name}` is on CurseForge, which needs an API key")]
    #[diagnostic(
        code(mcman::no_curseforge_key),
        help("Set `CURSEFORGE_API_KEY`, or add `curseforge_api_key = \"…\"` to mcman's config.toml (~/.config/mcman/config.toml on Linux).")
    )]
    NoCurseForgeKey { name: String },

    #[error("`{pack}` is a CurseForge modpack, which needs a CurseForge API key to read")]
    #[diagnostic(
        code(mcman::no_curseforge_key),
        help("Set `CURSEFORGE_API_KEY`, or add `curseforge_api_key = \"…\"` to mcman's config.toml (~/.config/mcman/config.toml on Linux).")
    )]
    NoCurseForgeKeyForPack { pack: String },

    #[error(transparent)]
    #[diagnostic(transparent)]
    CurseForgePack(#[from] Box<CurseForgePackError>),

    #[error(transparent)]
    #[diagnostic(transparent)]
    Repository(#[from] InvalidRepositoryName),

    #[error("the author of `{name}` does not allow downloading it outside CurseForge")]
    #[diagnostic(
        code(mcman::curseforge_download_not_allowed),
        help("Replace it in the pack with a copy from Modrinth or a direct url.")
    )]
    CurseForgeDownloadNotAllowed { name: String },

    #[error("neither the pack nor CurseForge gives a sha1, sha256 or sha512 for `{name}`")]
    #[diagnostic(code(mcman::no_usable_checksum))]
    NoUsableChecksum { name: String },

    #[error("there is no {kind} `{name}`")]
    #[diagnostic(code(mcman::not_found))]
    NotFound { kind: &'static str, name: String },

    #[error("no version matches `{requested}`")]
    #[diagnostic(code(mcman::no_matching_version))]
    NoMatchingVersion { requested: String },

    #[error("no version matches `{channel}`")]
    #[diagnostic(
        code(mcman::no_matching_version),
        help("Write `channel={channel}` instead of `version={channel}`.")
    )]
    ChannelWrittenAsVersion { channel: Channel },

    #[error("there is no installer for {loader}")]
    #[diagnostic(code(mcman::no_installer))]
    NoInstaller { loader: String },

    #[error("the installer of {loader} can only install a client from its window")]
    #[diagnostic(code(mcman::no_client_install))]
    NoClientInstall { loader: String },

    #[error("could not read `{installer}`")]
    #[diagnostic(code(mcman::unreadable_installer))]
    UnreadableInstaller {
        installer: String,
        #[source]
        source: zip::result::ZipError,
    },

    #[error("there is no stable release for Minecraft {minecraft}")]
    #[diagnostic(
        code(mcman::no_stable_release),
        help("Give the exact version to use a pre-release.")
    )]
    NoStableRelease { minecraft: String },

    #[error("{project} {version} has no {wanted}")]
    #[diagnostic(code(mcman::no_build_in_channel), help("{way_out}"))]
    NoBuildInChannel {
        project: Box<str>,
        version: Box<str>,
        wanted: &'static str,
        way_out: &'static str,
    },

    #[error("`channel=` picks the latest {project} build, but build {build} is already named")]
    #[diagnostic(
        code(mcman::channel_with_build),
        help("Take out `channel=` or `build=`.")
    )]
    ChannelWithBuild { project: String, build: String },

    #[error("`build=` needs `version=`, since every {project} version numbers its own builds")]
    #[diagnostic(code(mcman::build_without_version))]
    BuildWithoutVersion { project: String },

    #[error("`{name}` has no {platform} download")]
    #[diagnostic(code(mcman::no_platform_download))]
    NoPlatformDownload {
        name: String,
        platform: &'static str,
    },

    #[error("`{name}` is only linked to, at {url}")]
    #[diagnostic(
        code(mcman::hosted_elsewhere),
        help("Add the file itself with `use download`.")
    )]
    HostedElsewhere { name: String, url: String },

    #[error("`{name}` is paid, so it can't be downloaded")]
    #[diagnostic(
        code(mcman::spigot_paid),
        help("Add the file you bought with `use file`.")
    )]
    SpigotPaid { name: String },

    #[error("`{name}` isn't hosted on SpigotMC: {url}")]
    #[diagnostic(code(mcman::spigot_external), help("{way_out}"))]
    SpigotExternal {
        name: String,
        url: String,
        way_out: String,
    },

    #[error("could not get {locked} from SpigotMC, where the latest is {latest}")]
    #[diagnostic(
        code(mcman::spigot_version_unavailable),
        help("`mcman update` locks the latest one. A `version=` in the manifest has to change first.")
    )]
    SpigotVersionUnavailable {
        locked: String,
        latest: String,
        #[source]
        cause: Box<dyn std::error::Error + Send + Sync>,
    },

    #[error("the chosen version has no file named `{file}`")]
    #[diagnostic(code(mcman::no_such_file))]
    NoSuchFile { file: String },

    #[error("more than one file matches: {files}")]
    #[diagnostic(
        code(mcman::ambiguous_file),
        help("Name the one you want with `{property}`.")
    )]
    AmbiguousFile {
        files: String,
        property: &'static str,
    },

    #[error("`{file}` is not built for the loaders declared here")]
    #[diagnostic(
        code(mcman::no_build_for_platforms),
        help("Name one with `{property}=` to take it anyway.")
    )]
    NoBuildForPlatforms {
        file: String,
        property: &'static str,
    },

    #[error("`{name}` is more than one CurseForge project: {projects}")]
    #[diagnostic(
        code(mcman::ambiguous_slug),
        help("Write the numeric id of the one you want.")
    )]
    AmbiguousSlug { name: String, projects: String },

    #[error("`{name}` has builds for mod loaders and for plugin servers")]
    #[diagnostic(code(mcman::mod_or_plugin), help("Set `loader=`."))]
    ModOrPlugin { name: String },

    #[error("this is built from source, so it cannot be used inside a `package`")]
    #[diagnostic(
        code(mcman::nested_build),
        help("Use it outside the package. A package cannot build on another package's files.")
    )]
    NestedBuild,

    #[error("`select {path}` matches no file of the package's inputs")]
    #[diagnostic(code(mcman::nothing_selected))]
    NothingSelected { path: String },

    #[error("two `select`s write `{path}`")]
    #[diagnostic(code(mcman::selected_twice))]
    SelectedTwice { path: String },

    #[error("two inputs write `{path}`")]
    #[diagnostic(code(mcman::written_by_two_inputs))]
    WrittenByTwoInputs { path: String },

    #[error("a manifest read from a url has no local files beside it")]
    #[diagnostic(code(mcman::local_file_of_remote_manifest))]
    LocalFileOfRemoteManifest,

    #[error(transparent)]
    #[diagnostic(transparent)]
    Fs(#[from] FsError),

    #[error("`{name}` has both `modrinth.index.json` and `manifest.json`, so it is an mrpack and a CurseForge pack at once")]
    #[diagnostic(code(mcman::two_pack_formats))]
    TwoPackFormats { name: String },

    #[error("nothing at `{path}` in `{folder}`")]
    #[diagnostic(code(mcman::nothing_to_include))]
    NothingToIncludeAt { path: String, folder: String },

    #[error("no `pack.toml` or `modpack.json` in {place}")]
    #[diagnostic(code(mcman::no_pack_there))]
    NoPackIn {
        place: String,
        #[help]
        found: Option<String>,
    },

    #[error("{place} has both `pack.toml` and `modpack.json`, name one with `path=`")]
    #[diagnostic(code(mcman::two_packs_there))]
    TwoPackFiles { place: String },

    #[error("{place} is an mcman project, and including one isn't supported yet")]
    #[diagnostic(code(mcman::included_project))]
    UnsupportedProject { place: String },

    #[error("`{name}` is not a modpack")]
    #[diagnostic(code(mcman::not_a_modpack))]
    NotAModpack { name: String },

    #[error("`{used}` doesn't give a pack file to download")]
    #[diagnostic(code(mcman::no_pack_file))]
    NoPackFile { used: String },

    #[error("`{used}` gives several files")]
    #[diagnostic(
        code(mcman::several_pack_files),
        help("Name the pack's file with `files=`.")
    )]
    SeveralPackFiles { used: String },

    #[error("`{exclude}` matches nothing in the pack")]
    #[diagnostic(code(mcman::excluded_nothing))]
    ExcludedNothing { exclude: String },

    #[error("`{pattern}` is not a valid file pattern")]
    #[diagnostic(code(mcman::invalid_pattern))]
    InvalidPattern {
        pattern: String,
        #[source]
        source: glob::PatternError,
    },

    #[error(transparent)]
    #[diagnostic(transparent)]
    Git(#[from] GitError),

    #[error(transparent)]
    #[diagnostic(transparent)]
    Api(#[from] ApiError),

    #[error(transparent)]
    #[diagnostic(transparent)]
    Path(#[from] RelativePathError),

    #[error(transparent)]
    #[diagnostic(transparent)]
    Location(#[from] Box<LocationError>),

    #[error(transparent)]
    #[diagnostic(transparent)]
    Mrpack(#[from] Box<MrpackError>),

    #[error(transparent)]
    #[diagnostic(transparent)]
    Packwiz(#[from] Box<PackwizError>),

    #[error(transparent)]
    #[diagnostic(transparent)]
    Packweave(#[from] Box<PackweaveError>),

    #[error(transparent)]
    #[diagnostic(transparent)]
    Checksum(#[from] Box<ChecksumMismatch>),

    #[error(transparent)]
    #[diagnostic(transparent)]
    InvalidChecksums(#[from] ChecksumsError),

    #[error(transparent)]
    #[diagnostic(transparent)]
    Store(#[from] StoreError),

    #[error(transparent)]
    #[diagnostic(transparent)]
    StoreDownload(#[from] StoreDownloadError),
}

impl ProviderError {
    pub(crate) fn suggesting_channel(self, written_version: &str) -> Self {
        Channel::meant_by_version(written_version)
            .map_or(self, |channel| Self::ChannelWrittenAsVersion { channel })
    }
}

impl From<LocationError> for ProviderError {
    fn from(error: LocationError) -> Self {
        Self::Location(Box::new(error))
    }
}

impl From<CurseForgePackError> for ProviderError {
    fn from(error: CurseForgePackError) -> Self {
        Self::CurseForgePack(Box::new(error))
    }
}

impl From<MrpackError> for ProviderError {
    fn from(error: MrpackError) -> Self {
        Self::Mrpack(Box::new(error))
    }
}

impl From<PackwizError> for ProviderError {
    fn from(error: PackwizError) -> Self {
        Self::Packwiz(Box::new(error))
    }
}

impl From<PackweaveError> for ProviderError {
    fn from(error: PackweaveError) -> Self {
        Self::Packweave(Box::new(error))
    }
}

impl From<ChecksumMismatch> for ProviderError {
    fn from(error: ChecksumMismatch) -> Self {
        Self::Checksum(Box::new(error))
    }
}
