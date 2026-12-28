use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::unsup::pack::{
    update_path, UnsupBootstrap, UnsupChange, UnsupEnv, UnsupFile, UnsupHashFunction,
    UnsupManifest, UnsupManifestFormat, UnsupUpdate, UnsupVersion, UnsupVersions, BOOTSTRAP_JSON,
    MANIFEST_JSON,
};

pub struct UnsupTextFile {
    pub path: String,
    pub text: String,
}

pub struct UnsupPack {
    pub version: UnsupVersion,
    pub texts: Vec<UnsupTextFile>,
}

impl UnsupPack {
    pub fn next_version(
        published: Option<&UnsupBootstrap>,
        pack_name: &str,
        version_name: Option<&str>,
        mut files: Vec<UnsupFile>,
    ) -> serde_json::Result<Self> {
        files.sort_by(|a, b| (&a.path, &a.envs).cmp(&(&b.path, &b.envs)));

        let changes = published
            .map(|published| changes_between(&published.files, &files))
            .unwrap_or_default();
        let code = published.map_or(1, |published| {
            published.version.code + u32::from(!changes.is_empty())
        });
        let version = UnsupVersion {
            name: version_name.map_or_else(|| code.to_string(), str::to_owned),
            code,
        };

        let mut texts = Vec::new();

        if !changes.is_empty() {
            let update = UnsupUpdate {
                unsup_manifest: UnsupManifestFormat::Update,
                hash_function: UnsupHashFunction::Sha256,
                changes,
            };
            texts.push(json_file(update_path(code), &update)?);
        }

        let bootstrap = UnsupBootstrap {
            unsup_manifest: UnsupManifestFormat::Bootstrap,
            version: version.clone(),
            hash_function: UnsupHashFunction::Sha256,
            files,
        };
        texts.push(json_file(BOOTSTRAP_JSON.to_owned(), &bootstrap)?);

        let manifest = UnsupManifest {
            unsup_manifest: UnsupManifestFormat::Root,
            name: pack_name.to_owned(),
            versions: UnsupVersions {
                current: version.clone(),
            },
        };
        texts.push(json_file(MANIFEST_JSON.to_owned(), &manifest)?);

        Ok(Self { version, texts })
    }
}

fn json_file(path: String, value: &impl Serialize) -> serde_json::Result<UnsupTextFile> {
    let mut text = serde_json::to_string_pretty(value)?;
    text.push('\n');

    Ok(UnsupTextFile { path, text })
}

fn changes_between(before: &[UnsupFile], after: &[UnsupFile]) -> Vec<UnsupChange> {
    let mut envs_by_change: BTreeMap<UnsupChange, Vec<UnsupEnv>> = BTreeMap::new();

    for env in UnsupEnv::ALL {
        let before = files_of(before, env);
        let after = files_of(after, env);
        let paths: BTreeSet<&str> = before.keys().chain(after.keys()).copied().collect();

        for path in paths {
            let (from, to) = (before.get(path), after.get(path));
            let from_hash = from.map(|file| file.hash.clone());
            let to_hash = to.map(|file| file.hash.clone());

            if from_hash == to_hash {
                continue;
            }

            let change = UnsupChange {
                path: path.to_owned(),
                from_hash,
                from_size: from.map_or(0, |file| file.size),
                to_hash,
                to_size: to.map_or(0, |file| file.size),
                url: to.and_then(|file| file.url.clone()),
                envs: Vec::new(),
            };
            envs_by_change.entry(change).or_default().push(env);
        }
    }

    envs_by_change
        .into_iter()
        .map(|(change, envs)| UnsupChange { envs, ..change })
        .collect()
}

fn files_of(files: &[UnsupFile], env: UnsupEnv) -> BTreeMap<&str, &UnsupFile> {
    files
        .iter()
        .filter(|file| file.envs.contains(&env))
        .map(|file| (file.path.as_str(), file))
        .collect()
}
