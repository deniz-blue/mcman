use std::io::{Read, Seek};

use mcman_jar::{JarMetadata, MetadataFile, Nesting, UnreadableMetadata};

use crate::check::metadata::ModMetadata;

#[derive(Debug, Default)]
pub struct Jar {
    pub declared: Vec<(MetadataFile, Vec<ModMetadata>)>,
    pub nested: Vec<(Nesting, Jar)>,
    pub is_library: bool,
    pub unreadable: Option<String>,
}

impl Jar {
    pub fn read(bytes: impl Read + Seek) -> Jar {
        match JarMetadata::read(bytes) {
            Ok(metadata) => Jar::from(metadata),
            Err(_) => Jar {
                unreadable: Some("it is not a jar file".to_owned()),
                ..Jar::default()
            },
        }
    }

    pub fn declared_in(&self, file: MetadataFile) -> Option<&[ModMetadata]> {
        self.declared
            .iter()
            .find(|(declared, _)| *declared == file)
            .map(|(_, mods)| mods.as_slice())
    }
}

impl From<JarMetadata> for Jar {
    fn from(metadata: JarMetadata) -> Self {
        let mut unreadable = metadata
            .unreadable
            .into_iter()
            .map(|UnreadableMetadata { path, source }| {
                format!("bad {path}: {}", source.explanation())
            })
            .next_back();
        let declared = metadata
            .files
            .into_iter()
            .filter(|(file, _)| is_checked(*file))
            .map(|(file, mods)| {
                let mods = mods
                    .iter()
                    .map(|declared| ModMetadata::declared_in(file, declared))
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap_or_else(|reason| {
                        unreadable = Some(format!("bad {}: {reason}", file.path()));
                        Vec::new()
                    });

                (file, mods)
            })
            .collect();
        let nested = metadata.nested.into_iter();

        Self {
            declared,
            nested: nested
                .map(|(nesting, inner)| (nesting, Jar::from(inner)))
                .collect(),
            is_library: metadata.is_library,
            unreadable,
        }
    }
}

fn is_checked(file: MetadataFile) -> bool {
    !matches!(
        file,
        MetadataFile::McmodInfo | MetadataFile::SpongePluginsJson
    )
}
