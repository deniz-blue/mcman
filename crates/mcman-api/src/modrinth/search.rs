use serde::{Deserialize, Serialize};

use crate::modrinth::{
    ModrinthHashAlgorithm, ModrinthProjectId, ModrinthProjectType, ModrinthVersionType,
};

#[derive(Clone, Debug, Default)]
pub struct ModrinthSearch {
    pub text: String,
    pub project_type: Option<ModrinthProjectType>,
    pub loaders: Vec<String>,
    pub game_versions: Vec<String>,
    pub limit: u32,
}

impl ModrinthSearch {
    pub fn parameters(&self) -> Vec<(&'static str, String)> {
        let project_type: Vec<String> = self.project_type.iter().map(ToString::to_string).collect();
        let any_of = |facet: &str, values: &[String]| -> Vec<String> {
            values
                .iter()
                .map(|value| format!("{facet}:{value}"))
                .collect()
        };
        let facets: Vec<Vec<String>> = [
            any_of("project_type", &project_type),
            any_of("categories", &self.loaders),
            any_of("versions", &self.game_versions),
        ]
        .into_iter()
        .filter(|facet| !facet.is_empty())
        .collect();

        let mut parameters = vec![
            ("query", self.text.clone()),
            ("limit", self.limit.to_string()),
            (
                "facets",
                serde_json::to_string(&facets).expect("lists of strings are valid JSON"),
            ),
        ];
        if self.text.is_empty() {
            parameters.push(("index", "downloads".to_owned()));
        }

        parameters
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct ModrinthSearchHit {
    pub project_id: ModrinthProjectId,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub downloads: u64,
    pub icon_url: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ModrinthSearchResults {
    pub hits: Vec<ModrinthSearchHit>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ModrinthFileUpdates {
    pub hashes: Vec<String>,
    pub algorithm: ModrinthHashAlgorithm,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub loaders: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub game_versions: Vec<String>,
    pub version_types: Vec<ModrinthVersionType>,
}
