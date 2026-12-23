use std::ops::Range;

use kdl_language_server::{nodes, Document, Link as Clickable, NodeAt};
use mcman_model::{
    addons::{version_request::VersionRequest, AddonKind},
    manifest::Manifest,
    value::ModelValue,
};
use mcman_ops::editing::Link;
use url::Url;

use crate::lookups;

pub fn to_pages(document: &Document) -> Vec<Clickable> {
    nodes(&Manifest::describe(), &document.text)
        .iter()
        .flat_map(pages)
        .collect()
}

fn pages(node: &NodeAt) -> Vec<Clickable> {
    let project = node
        .written
        .iter()
        .find_map(|written| match lookups::value_of(written)? {
            ModelValue::AddonProject(kind) if !written.text.is_empty() => Some((written, kind)),
            _ => None,
        });
    let Some((project, kind)) = project else {
        return Vec::new();
    };
    let version = lookups::written_as(node, ModelValue::AddonVersion(kind))
        .filter(|version| VersionRequest::of(Some(&version.text)).exact().is_some());
    let page = |version: Option<String>| match kind {
        AddonKind::Modrinth => Some(Link::Modrinth {
            project: project.text.clone(),
            version,
        }),
        AddonKind::GitHub => Some(Link::GitHub {
            repository: project.text.clone(),
            tag: version,
            asset: None,
        }),
        _ => None,
    };
    let clickable = |range: &Range<usize>, link: Option<Link>| {
        Some(Clickable {
            range: range.clone(),
            target: Url::parse(&link?.address()?).ok()?,
        })
    };
    let of_version =
        version.and_then(|version| clickable(&version.range, page(Some(version.text.clone()))));

    clickable(&project.range, page(None))
        .into_iter()
        .chain(of_version)
        .collect()
}
