use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MojangOs {
    Linux,
    Osx,
    Windows,
}

impl MojangOs {
    pub fn name(self) -> &'static str {
        match self {
            Self::Linux => "linux",
            Self::Osx => "osx",
            Self::Windows => "windows",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MojangEnvironment {
    pub os: MojangOs,
    pub arch: String,
    pub features: BTreeSet<String>,
}

impl MojangEnvironment {
    pub fn current() -> Option<Self> {
        let os = match std::env::consts::OS {
            "linux" => MojangOs::Linux,
            "macos" => MojangOs::Osx,
            "windows" => MojangOs::Windows,
            _ => return None,
        };

        Some(Self {
            os,
            arch: std::env::consts::ARCH.to_owned(),
            features: BTreeSet::new(),
        })
    }

    pub fn arch_bits(&self) -> &'static str {
        if self.arch.contains("64") {
            "64"
        } else {
            "32"
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MojangRuleAction {
    Allow,
    Disallow,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MojangOsRule {
    pub name: Option<MojangOs>,
    pub arch: Option<String>,
    pub version: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MojangRule {
    pub action: MojangRuleAction,
    pub os: Option<MojangOsRule>,
    #[serde(default)]
    pub features: BTreeMap<String, bool>,
}

impl MojangRule {
    pub fn matches(&self, environment: &MojangEnvironment) -> bool {
        let os_matches = self.os.as_ref().is_none_or(|os| {
            os.version.is_none()
                && os.name.is_none_or(|name| name == environment.os)
                && os
                    .arch
                    .as_ref()
                    .is_none_or(|arch| *arch == environment.arch)
        });
        let features_match = self
            .features
            .iter()
            .all(|(feature, wanted)| environment.features.contains(feature) == *wanted);

        os_matches && features_match
    }
}

/// No rules allow; otherwise the last rule that matches decides, and none matching disallows.
pub fn rules_allow(rules: &[MojangRule], environment: &MojangEnvironment) -> bool {
    if rules.is_empty() {
        return true;
    }

    rules
        .iter()
        .rfind(|rule| rule.matches(environment))
        .is_some_and(|rule| rule.action == MojangRuleAction::Allow)
}
