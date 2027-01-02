use std::ops::Range;

use mcman_api::modrinth::ModrinthProjectId;
use mcman_check::report::{check_without_downloading, CheckedTarget};
use mcman_editing::providers::modrinth::releases_of;
use mcman_kdl_lsp::{nodes, Document, DocumentFinding, DocumentSeverity, NodeAt};
use mcman_model::{
    addons::channel::Channel, flat::from_manifest_collecting, manifest::Manifest,
    version::exact_version,
};
use mcman_resolve::{concurrency::join_at_most, context::AppContext, project::Project};
use miette::{Diagnostic, SourceSpan};

use crate::{lookups, pack::Surroundings};

const AT_ONCE: usize = 4;

pub fn in_text(text: &str) -> Vec<DocumentFinding> {
    let read = Manifest::read_text(text);
    let (flat, errors) = from_manifest_collecting(&read.manifest);
    let finding = |range: Range<usize>, severity, message: String| DocumentFinding {
        range: without_padding(text, range),
        severity,
        message,
    };
    let unreadable = read.errors.iter().map(|error| {
        let range = error.at.offset()..error.at.offset() + error.at.len();

        finding(range, DocumentSeverity::Error, error.message.clone())
    });
    let conflicting = errors.iter().map(|error| {
        let range = error
            .labels()
            .and_then(|mut labels| labels.next())
            .map_or(0..0, |label| label.offset()..label.offset() + label.len());
        let message = match error.help() {
            Some(help) => format!("{error}\n{help}"),
            None => error.to_string(),
        };

        finding(range, DocumentSeverity::Error, message)
    });
    let doubtful = flat.warnings.iter().map(|warning| {
        let span = warning.span();
        let range = span.offset()..span.offset() + span.len();

        finding(range, DocumentSeverity::Warning, warning.to_string())
    });

    unreadable.chain(conflicting).chain(doubtful).collect()
}

fn without_padding(text: &str, range: Range<usize>) -> Range<usize> {
    let end = range.end.min(text.len());
    let start = range.start.min(end);
    let Some(written) = text.get(start..end) else {
        return start..end;
    };
    let lead = written.len() - written.trim_start().len();

    start + lead..start + lead + written.trim().len()
}

pub async fn from_lockfile(context: &AppContext, document: &Document) -> Vec<DocumentFinding> {
    let Some(path) = &document.path else {
        return Vec::new();
    };
    let Ok(project) = Project::from_text(path.clone(), document.text.to_string()) else {
        return Vec::new();
    };

    match check_without_downloading(context, &project).await {
        Ok(Some(targets)) => on_declaring_nodes(&document.text, &targets),
        Ok(None) | Err(_) => Vec::new(),
    }
}

fn on_declaring_nodes(text: &str, targets: &[CheckedTarget]) -> Vec<DocumentFinding> {
    let mut found: Vec<(DocumentFinding, Vec<&str>)> = Vec::new();

    for target in targets {
        for finding in &target.findings {
            let severity = match finding.severity {
                mcman_check::finding::Severity::Error => DocumentSeverity::Error,
                mcman_check::finding::Severity::Warning => DocumentSeverity::Warning,
            };
            let message = finding.to_string();

            for entry in &finding.manifest_entries {
                let range = first_line(text, entry.span);
                let held = found.iter_mut().find(|(held, _)| {
                    held.range == range && held.severity == severity && held.message == message
                });

                if let Some((_, names)) = held {
                    names.push(&target.name);
                } else {
                    let finding = DocumentFinding {
                        range,
                        severity,
                        message: message.clone(),
                    };
                    found.push((finding, vec![&target.name]));
                }
            }
        }
    }

    found
        .into_iter()
        .map(|(finding, names)| match targets.len() {
            1 => finding,
            _ => DocumentFinding {
                message: format!("{}\nin {}", finding.message, names.join(", ")),
                ..finding
            },
        })
        .collect()
}

fn first_line(text: &str, node: SourceSpan) -> Range<usize> {
    let range = without_padding(text, node.offset()..node.offset() + node.len());
    let written = text.get(range.clone()).unwrap_or_default();
    let line = written.lines().next().unwrap_or_default().trim_end();

    range.start..range.start + line.len()
}

pub async fn from_services(context: &AppContext, document: &Document) -> Vec<DocumentFinding> {
    let manifest = Manifest::read_text(&document.text).manifest;
    let entries = nodes(&Manifest::describe(), &document.text);

    let tasks = entries
        .into_iter()
        .map(|node| check(context, &manifest, node));

    join_at_most(AT_ONCE, tasks)
        .await
        .into_iter()
        .flatten()
        .collect()
}

fn place_in_words(minecraft: Option<&str>, loaders: &[String]) -> String {
    let place: Vec<String> = [
        minecraft.map(|minecraft| format!("Minecraft {minecraft}")),
        (!loaders.is_empty()).then(|| format!("on {}", loaders.join(" or "))),
    ]
    .into_iter()
    .flatten()
    .collect();

    place.join(" ")
}

fn nothing_to_take(project: &str, place: &str, has_releases: bool) -> String {
    if has_releases {
        let for_place = if place.is_empty() {
            String::new()
        } else {
            format!(" for {place}")
        };

        format!(
            "`{project}` has only early versions{for_place}; write channel=\"beta\" or \"alpha\""
        )
    } else if place.is_empty() {
        format!("`{project}` has no versions")
    } else {
        format!("no version of `{project}` is for {place}")
    }
}

async fn check(context: &AppContext, manifest: &Manifest, node: NodeAt) -> Option<DocumentFinding> {
    let project = lookups::modrinth_project(&node)?;
    let surroundings = Surroundings::of(manifest, node.range.start);
    let finding = |range: &Range<usize>, severity, message| {
        Some(DocumentFinding {
            range: range.clone(),
            severity,
            message,
        })
    };

    if lookups::project(context, &project.text)
        .await
        .ok()?
        .is_none()
    {
        let message = format!("Modrinth has no project `{}`", project.text);
        return finding(&project.range, DocumentSeverity::Error, message);
    }

    let fitting = lookups::releases(context, &surroundings, &node, &project.text)
        .await
        .ok()?;
    let loaders = context
        .modrinth_projects
        .loaders_to_filter_by(
            &context.modrinth(),
            &ModrinthProjectId(project.text.clone()),
            lookups::modrinth_loader(&node),
            surroundings.platform_loaders(),
        )
        .await
        .ok()?;
    let place = place_in_words(surroundings.minecraft(), &loaders);
    let pinned = lookups::modrinth_version(&node)
        .filter(|version| exact_version(Some(&version.text)).is_some());

    let Some(pinned) = pinned else {
        let taken = lookups::release_fitting(context, &surroundings, &node, &project.text)
            .await
            .ok()?;
        let message = nothing_to_take(&project.text, &place, !fitting.is_empty());

        return finding(&project.range, DocumentSeverity::Warning, message)
            .filter(|_| taken.is_none());
    };
    if fitting
        .iter()
        .any(|found| found.version.is_written_as(&pinned.text))
    {
        return None;
    }

    let every = releases_of(context, &project.text, None, Vec::new(), None)
        .await
        .ok()?;

    if every
        .iter()
        .any(|found| found.version.is_written_as(&pinned.text))
    {
        let message = format!("version `{}` is not for {place}", pinned.text);
        finding(&pinned.range, DocumentSeverity::Warning, message)
    } else {
        let way_out = Channel::meant_by_version(&pinned.text)
            .map(|channel| format!("; write channel={channel}"))
            .unwrap_or_default();
        let message = format!(
            "`{}` has no version `{}`{way_out}",
            project.text, pinned.text
        );
        finding(&pinned.range, DocumentSeverity::Error, message)
    }
}
