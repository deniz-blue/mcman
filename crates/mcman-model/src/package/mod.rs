use kdl::{KdlDocument, KdlNode};
use mcman_kdl::{
    push_child, reject_node, Errors, KdlMaybeRead, KdlNamedNode, KdlRead, KdlVariant, KdlWrite,
    Reader,
};

use crate::{
    addons::{download::DownloadAddon, AddonSource, PackageMeta},
    package::{
        archive::Archive,
        artifact::PackageArtifact,
        build::PackageBuild,
        folder::{PinnedFile, PinnedFolder},
        recipe::BuildRecipe,
        source::{git::Git, text::TextInput, PinnedInput},
    },
};

pub mod archive;
pub mod artifact;
pub mod build;
pub mod folder;
mod local_download;
pub mod recipe;
pub mod source;

const PACKAGE_NODES: &[&str] = &[
    DownloadAddon::TYPE_NAME,
    Git::NODE_NAME,
    PinnedFolder::NODE_NAME,
    PinnedFile::NODE_NAME,
    Archive::NODE_NAME,
    TextInput::NODE_NAME,
    AddonSource::NODE_NAME,
    PackageBuild::NODE_NAME,
    PackageArtifact::NODE_NAME,
];

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ResolvedPackage {
    pub inputs: Vec<PinnedInput>,
    pub recipe: BuildRecipe,
    pub meta: PackageMeta,
    pub source: Option<AddonSource>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ResolvedPackageHash(pub blake3::Hash);

impl ResolvedPackage {
    pub fn of_inputs(inputs: Vec<PinnedInput>) -> Self {
        Self {
            inputs,
            ..Self::default()
        }
    }

    pub fn id(&self) -> ResolvedPackageHash {
        let mut unmarked = Self {
            meta: PackageMeta::default(),
            source: None,
            ..self.clone()
        };
        for input in &mut unmarked.inputs {
            match input {
                PinnedInput::Folder(folder) => {
                    for file in &mut folder.files {
                        file.url = None;
                    }
                }
                PinnedInput::Download(_)
                | PinnedInput::Git(_)
                | PinnedInput::Archive(_)
                | PinnedInput::Text(_)
                | PinnedInput::Profile(_) => {}
            }
        }

        ResolvedPackageHash(kdl_hash(unmarked.to_named_kdl()))
    }

    pub fn downloads(&self) -> impl Iterator<Item = &DownloadAddon> {
        self.inputs.iter().filter_map(|input| match input {
            PinnedInput::Download(download) => Some(download),
            PinnedInput::Git(_)
            | PinnedInput::Folder(_)
            | PinnedInput::Archive(_)
            | PinnedInput::Text(_)
            | PinnedInput::Profile(_) => None,
        })
    }

    pub fn plain_downloads(&self) -> Option<Vec<&DownloadAddon>> {
        let downloads: Vec<&DownloadAddon> = self.downloads().collect();
        let is_plain = self.recipe.build.is_none()
            && self.recipe.artifacts.is_empty()
            && downloads.len() == self.inputs.len();

        is_plain.then_some(downloads)
    }

    pub(crate) fn read_children(
        children: &[&KdlNode],
        errors: &mut Errors,
        meta: PackageMeta,
    ) -> Self {
        let mut package = Self {
            meta,
            ..Self::default()
        };

        for child in children {
            if package.recipe.read_child(child, errors) {
                continue;
            }

            match child.name().value() {
                DownloadAddon::TYPE_NAME => package
                    .inputs
                    .push(PinnedInput::read_download(child, errors)),
                AddonSource::NODE_NAME => {
                    package.source = AddonSource::read_with(&mut Reader::new(child, errors));
                }
                Git::NODE_NAME => package
                    .inputs
                    .push(PinnedInput::Git(Git::read_node(child, errors))),
                Archive::NODE_NAME => package
                    .inputs
                    .push(PinnedInput::Archive(Archive::read_node(child, errors))),
                TextInput::NODE_NAME => package
                    .inputs
                    .push(PinnedInput::Text(TextInput::read_node(child, errors))),
                PinnedFolder::NODE_NAME => {
                    package
                        .inputs
                        .push(PinnedInput::Folder(PinnedFolder::read_folder(
                            child, errors,
                        )));
                }
                PinnedFile::NODE_NAME => package
                    .last_folder()
                    .files
                    .push(PinnedFile::read_node(child, errors)),
                _ => reject_node(child, errors, PACKAGE_NODES),
            }
        }

        package
    }

    fn last_folder(&mut self) -> &mut PinnedFolder {
        if !matches!(self.inputs.last(), Some(PinnedInput::Folder(_))) {
            self.inputs
                .push(PinnedInput::Folder(PinnedFolder::default()));
        }

        match self.inputs.last_mut() {
            Some(PinnedInput::Folder(folder)) => folder,
            _ => unreachable!("a folder was just pushed"),
        }
    }
}

impl KdlNamedNode for ResolvedPackage {
    const NODE_NAME: &'static str = "package";
    const MEANING: &'static str = "what a lockfile entry installs";
}

impl From<DownloadAddon> for ResolvedPackage {
    fn from(download: DownloadAddon) -> Self {
        Self::of_inputs(vec![PinnedInput::Download(download)])
    }
}

impl KdlRead for ResolvedPackage {
    fn read(reader: &mut Reader) -> Self {
        let meta = PackageMeta::read(reader);
        let children: Vec<&KdlNode> = reader.children().iter().collect();

        Self::read_children(&children, reader.errors(), meta)
    }
}

impl KdlWrite for ResolvedPackage {
    fn write(&self, node: &mut KdlNode) {
        self.meta.write(node);
        if let Some(source) = &self.source {
            push_child(node, source.to_named_kdl());
        }
        let mut follows_a_folder = false;

        for input in &self.inputs {
            match input {
                PinnedInput::Download(download) => {
                    push_child(node, download.to_kdl(DownloadAddon::TYPE_NAME))
                }
                PinnedInput::Git(git) => push_child(node, git.to_named_kdl()),
                PinnedInput::Archive(archive) => push_child(node, archive.to_named_kdl()),
                PinnedInput::Text(text) => push_child(node, text.to_named_kdl()),
                PinnedInput::Profile(profile) => push_child(node, profile.to_named_kdl()),
                PinnedInput::Folder(folder) => {
                    folder.write(node, follows_a_folder);
                    follows_a_folder = true;
                }
            }
        }

        self.recipe.write(node);
    }
}

pub(crate) fn kdl_hash(node: KdlNode) -> blake3::Hash {
    let mut document = KdlDocument::new();
    document.nodes_mut().push(node);
    document.autoformat();

    blake3::hash(document.to_string().as_bytes())
}
