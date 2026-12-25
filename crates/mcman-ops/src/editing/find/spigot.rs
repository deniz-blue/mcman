use mcman_api::spiget::{SpigetClient, SpigetResource};
use miette::{IntoDiagnostic, Result};

use crate::{
    context::AppContext,
    editing::{
        find::{FindRequest, Found, Then, RESULTS},
        Candidate, Link,
    },
    resolve::addon::spigot::{client, find_resource},
};

fn found(client: &SpigetClient, resource: SpigetResource, version: Option<String>) -> Found {
    let candidate = Candidate::Spigot {
        resource: resource.id.to_string(),
        title: resource.name.clone(),
        version: version.clone(),
    };
    let refusal = match (resource.premium, resource.external) {
        (true, _) => Some("paid"),
        (false, true) => Some("not hosted on SpigotMC"),
        (false, false) => None,
    };
    let can_be_added = refusal.is_none();
    let note = refusal.map_or_else(|| version.unwrap_or_default(), str::to_owned);

    Found {
        can_be_added,
        downloads: Some(resource.downloads),
        icon: Some(client.icon_url(resource.id)),
        ..Found::new(resource.name, Then::Add(candidate))
            .described(resource.tag)
            .noted(note)
    }
}

pub async fn find(
    ctx: &AppContext,
    request: &FindRequest,
    link: Option<Link>,
) -> Result<Vec<Found>> {
    let client = client(ctx);

    if let Some(Link::Spigot { resource, version }) = link {
        let named = find_resource(&client, &resource).await.into_diagnostic()?;

        return Ok(vec![found(&client, named, version)]);
    }

    let resources = client
        .search(request.text.trim(), RESULTS)
        .await
        .into_diagnostic()?;

    Ok(resources
        .into_iter()
        .filter(|resource| !resource.premium)
        .map(|resource| found(&client, resource, None))
        .collect())
}
