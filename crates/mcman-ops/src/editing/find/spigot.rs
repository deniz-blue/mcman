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
    let note = match resource.external {
        true => "not hosted on SpigotMC".to_owned(),
        false => version.unwrap_or_default(),
    };

    Found {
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
