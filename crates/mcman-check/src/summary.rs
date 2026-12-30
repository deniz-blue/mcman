use std::collections::HashSet;

use crate::{
    finding::{Finding, Problem, Severity},
    report::CheckedTarget,
};

pub struct TargetsWithTheSameFindings {
    pub targets: Vec<String>,
    pub findings: Vec<(Severity, String)>,
}

pub struct CheckSummary {
    pub groups: Vec<TargetsWithTheSameFindings>,
    pub errors: usize,
    pub warnings: usize,
}

impl CheckSummary {
    pub fn of(targets: &[CheckedTarget]) -> Self {
        let mut groups: Vec<TargetsWithTheSameFindings> = Vec::new();
        let mut errors = HashSet::new();
        let mut warnings = HashSet::new();

        for target in targets.iter().filter(|target| !target.findings.is_empty()) {
            for finding in &target.findings {
                match finding.severity {
                    Severity::Error => errors.insert(cause(finding)),
                    Severity::Warning => warnings.insert(cause(finding)),
                };
            }
            let findings: Vec<(Severity, String)> = target
                .findings
                .iter()
                .map(|finding| (finding.severity, finding.to_string()))
                .collect();
            match groups.iter_mut().find(|group| group.findings == findings) {
                Some(group) => group.targets.push(target.name.clone()),
                None => groups.push(TargetsWithTheSameFindings {
                    targets: vec![target.name.clone()],
                    findings,
                }),
            }
        }

        Self {
            groups,
            errors: errors.len(),
            warnings: warnings.len(),
        }
    }

    pub fn counts(&self) -> String {
        let counted = |count, word: &str| match count {
            0 => None,
            1 => Some(format!("1 {word}")),
            _ => Some(format!("{count} {word}s")),
        };
        let counts: Vec<String> = [
            counted(self.errors, Severity::Error.name()),
            counted(self.warnings, Severity::Warning.name()),
        ]
        .into_iter()
        .flatten()
        .collect();

        if counts.is_empty() {
            "Nothing wrong found.".to_owned()
        } else {
            counts.join(", ")
        }
    }
}

fn cause(finding: &Finding) -> String {
    match &finding.problem {
        Problem::MissingDependency { id, .. } => format!("missing {id}"),
        problem => problem.to_string(),
    }
}
