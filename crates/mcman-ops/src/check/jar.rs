use std::io::{Cursor, Read, Seek};

use cafebabe::{
    attributes::{Annotation, AnnotationElementValue, AttributeData},
    descriptors::FieldType,
    parse_class_with_options, ParseOptions,
};
use mcman_types::Side;
use memchr::memmem;
use zip::ZipArchive;

use crate::check::metadata::{JarManifest, MetadataFile, ModMetadata};

const MOD_ANNOTATION: &str = "net/neoforged/fml/common/Mod";
const JARJAR: &str = "META-INF/jarjar/metadata.json";
const MANIFEST: &str = "META-INF/MANIFEST.MF";
const DEEPEST_NESTING: u32 = 8;

#[derive(Debug, Default)]
pub struct Jar {
    pub declared: Vec<(MetadataFile, Vec<ModMetadata>)>,
    pub nested: Vec<(Nesting, Jar)>,
    pub is_library: bool,
    pub unreadable: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nesting {
    Fabric,
    Quilt,
    JarJar,
}

impl Jar {
    pub fn read(bytes: impl Read + Seek) -> Jar {
        Self::read_nested(bytes, 0)
    }

    pub fn declared_in(&self, file: MetadataFile) -> Option<&[ModMetadata]> {
        self.declared
            .iter()
            .find(|(declared, _)| *declared == file)
            .map(|(_, mods)| mods.as_slice())
    }

    fn read_nested(bytes: impl Read + Seek, depth: u32) -> Jar {
        let mut jar = Jar::default();
        let Ok(mut archive) = ZipArchive::new(bytes) else {
            jar.unreadable = Some("it is not a jar file".to_owned());
            return jar;
        };
        let manifest = text_of(&mut archive, MANIFEST).unwrap_or_default();
        let values = JarManifest {
            implementation_version: manifest_value(&manifest, "Implementation-Version"),
        };
        jar.is_library = manifest_value(&manifest, "FMLModType").is_some()
            || archive.file_names().any(|name| {
                name.starts_with("META-INF/services/net.neoforged")
                    || name.starts_with("META-INF/services/net.minecraftforge")
            });
        let mut nested: Vec<(Nesting, String)> = Vec::new();

        for file in MetadataFile::ALL {
            let Some(text) = text_of(&mut archive, file.path()) else {
                continue;
            };
            match file.read(&text, &values) {
                Ok(declared) => {
                    let listed_by = match file {
                        MetadataFile::QuiltModJson => Nesting::Quilt,
                        _ => Nesting::Fabric,
                    };
                    nested.extend(
                        declared
                            .nested_jars
                            .into_iter()
                            .map(|path| (listed_by, path)),
                    );
                    jar.declared.push((file, declared.mods));
                }
                Err(error) => {
                    jar.unreadable = Some(format!("bad {}: {error}", file.path()));
                    jar.declared.push((file, Vec::new()));
                }
            }
        }

        if let Some(listed) = text_of(&mut archive, JARJAR) {
            match jarjar_paths(&listed) {
                Ok(paths) => {
                    nested.extend(paths.into_iter().map(|path| (Nesting::JarJar, path)));
                }
                Err(error) => jar.unreadable = Some(format!("bad {JARJAR}: {error}")),
            }
        }

        if depth == 0 {
            jar.read_neoforge_side(&mut archive);
        }

        if depth < DEEPEST_NESTING {
            for (nesting, path) in nested {
                let Some(contents) = bytes_of(&mut archive, path.trim_start_matches('/')) else {
                    continue;
                };
                let inner = Self::read_nested(Cursor::new(contents), depth + 1);
                jar.nested.push((nesting, inner));
            }
        }

        jar
    }

    fn read_neoforge_side(&mut self, archive: &mut ZipArchive<impl Read + Seek>) {
        let undecided = self
            .declared_in(MetadataFile::NeoForgeModsToml)
            .is_some_and(|mods| mods.iter().any(|read| read.runs_on == Side::Both));
        if !undecided {
            return;
        }
        let side = entry_points_side(archive);

        for (file, mods) in &mut self.declared {
            if *file == MetadataFile::NeoForgeModsToml {
                for read in mods.iter_mut().filter(|read| read.runs_on == Side::Both) {
                    read.runs_on = side;
                }
            }
        }
    }
}

fn entry_points_side(archive: &mut ZipArchive<impl Read + Seek>) -> Side {
    let descriptor = format!("L{MOD_ANNOTATION};");
    let mentions_mod = memmem::Finder::new(&descriptor);
    let mut only: Option<Side> = None;
    let mut class = Vec::new();

    for index in 0..archive.len() {
        class.clear();
        let Ok(mut entry) = archive.by_index(index) else {
            continue;
        };
        if !entry.name().ends_with(".class") || entry.read_to_end(&mut class).is_err() {
            continue;
        }
        if mentions_mod.find(&class).is_none() {
            continue;
        }
        let mut options = ParseOptions::default();
        options.parse_bytecode(false);
        let Ok(parsed) = parse_class_with_options(&class, &options) else {
            continue;
        };
        let entry_points = parsed
            .attributes
            .iter()
            .filter_map(|attribute| match &attribute.data {
                AttributeData::RuntimeVisibleAnnotations(annotations) => Some(annotations),
                _ => None,
            })
            .flatten()
            .filter(|annotation| is_mod_annotation(annotation));

        for annotation in entry_points {
            match (annotation_side(annotation), only) {
                (Side::Both, _) => return Side::Both,
                (side, Some(held)) if held != side => return Side::Both,
                (side, _) => only = Some(side),
            }
        }
    }

    only.unwrap_or(Side::Both)
}

fn is_mod_annotation(annotation: &Annotation<'_>) -> bool {
    matches!(
        &annotation.type_descriptor.field_type,
        FieldType::Object(name) if **name == *MOD_ANNOTATION
    )
}

fn annotation_side(annotation: &Annotation<'_>) -> Side {
    let dists: Vec<&str> = annotation
        .elements
        .iter()
        .filter(|element| element.name == "dist")
        .flat_map(|element| match &element.value {
            AnnotationElementValue::ArrayValue(values) => values.as_slice(),
            single => std::slice::from_ref(single),
        })
        .filter_map(|value| match value {
            AnnotationElementValue::EnumConstant { const_name, .. } => Some(const_name.as_ref()),
            _ => None,
        })
        .collect();

    match dists.as_slice() {
        ["CLIENT"] => Side::Client,
        ["DEDICATED_SERVER"] => Side::Server,
        _ => Side::Both,
    }
}

fn jarjar_paths(text: &str) -> Result<Vec<String>, serde_json::Error> {
    #[derive(serde::Deserialize)]
    struct Listed {
        jars: Vec<Contained>,
    }
    #[derive(serde::Deserialize)]
    struct Contained {
        path: String,
    }

    let listed: Listed = serde_json::from_str(text)?;

    Ok(listed.jars.into_iter().map(|jar| jar.path).collect())
}

fn bytes_of(archive: &mut ZipArchive<impl Read + Seek>, path: &str) -> Option<Vec<u8>> {
    let mut entry = archive.by_name(path).ok()?;
    let mut contents = Vec::new();
    entry.read_to_end(&mut contents).ok()?;

    Some(contents)
}

fn text_of(archive: &mut ZipArchive<impl Read + Seek>, path: &str) -> Option<String> {
    bytes_of(archive, path).map(|contents| String::from_utf8_lossy(&contents).into_owned())
}

fn manifest_value(manifest: &str, key: &str) -> Option<String> {
    let unwrapped = manifest.replace("\r\n", "\n").replace("\n ", "");

    unwrapped
        .lines()
        .take_while(|line| !line.is_empty())
        .find_map(|line| {
            let value = line.strip_prefix(key)?.strip_prefix(':')?;

            Some(value.trim().to_owned())
        })
}
