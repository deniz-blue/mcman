use mcman_api::maven::MavenClient;
use mcman_model::addons::{maven::MavenAddon, AddonSource};
use miette::{miette, IntoDiagnostic, Result};

use crate::{
    context::AppContext,
    editing::{
        candidate::Candidate,
        find::{FindRequest, NextStep, SearchResult},
        link::Link,
    },
};

const LISTED: usize = 50;

fn coordinate(text: &str) -> Option<(String, String, Option<String>)> {
    let mut words = text.split_whitespace();
    let (group, artifact) = words.next()?.split_once(':')?;
    let repository = words.next().map(str::to_owned);

    (!group.is_empty() && !artifact.is_empty())
        .then(|| (group.to_owned(), artifact.to_owned(), repository))
}

pub async fn find(
    ctx: &AppContext,
    request: &FindRequest,
    link: Option<Link>,
) -> Result<Vec<SearchResult>> {
    let wanted = match link {
        Some(Link::Maven {
            group,
            artifact,
            repository,
        }) => Some((group, artifact, repository)),
        _ => coordinate(&request.text),
    };
    let Some((group, artifact, repository)) = wanted else {
        return Ok(Vec::new());
    };
    let client = MavenClient::new(
        ctx.cached_http.clone(),
        repository.as_deref().unwrap_or(&ctx.api_urls.maven_central),
    );
    let found = client.find_metadata(&group, &artifact).await;
    let Some(metadata) = found.into_diagnostic()? else {
        return Err(match &repository {
            Some(url) => miette!("{url} has no {group}:{artifact}"),
            None => miette!(
                "Maven Central has no {group}:{artifact}, add its repository URL after a space"
            ),
        });
    };
    let version_of = |version: Option<String>| {
        NextStep::Add(Candidate::from(AddonSource::Maven(MavenAddon {
            group: group.clone(),
            artifact: artifact.clone(),
            repository: repository.clone(),
            version,
            classifier: None,
            extension: None,
        })))
    };
    let latest = metadata.release.clone().or(metadata.latest.clone());
    let latest =
        SearchResult::new("latest release", version_of(None)).with_note(latest.unwrap_or_default());

    Ok([latest]
        .into_iter()
        .chain(
            metadata
                .versions
                .iter()
                .rev()
                .take(LISTED)
                .map(|version| SearchResult::new(version, version_of(Some(version.clone())))),
        )
        .collect())
}
