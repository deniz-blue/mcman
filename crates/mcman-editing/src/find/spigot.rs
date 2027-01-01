use mcman_api::spiget::{SpigetClient, SpigetResource};
use mcman_model::addons::{spigot::SpigotAddon, AddonSource};
use miette::{IntoDiagnostic, Result};

use crate::find::{FindRequest, NextStep, SearchResult, RESULTS};
use mcman_resolve::{addon::spigot::find_resource, context::AppContext};

fn found_resource(
    client: &SpigetClient,
    resource: SpigetResource,
    version: Option<String>,
) -> SearchResult {
    let addon = AddonSource::Spigot(SpigotAddon {
        resource: resource.id.to_string(),
        version: version.clone(),
    });
    let refusal = match (resource.premium, resource.external) {
        (true, _) => Some("paid"),
        (false, true) => Some("not hosted on SpigotMC"),
        (false, false) => None,
    };
    let can_be_added = refusal.is_none();
    let note = refusal.map_or_else(|| version.unwrap_or_default(), str::to_owned);

    SearchResult {
        can_be_added,
        downloads: Some(resource.downloads),
        icon: Some(client.icon_url(resource.id)),
        ..SearchResult::new(resource.name, NextStep::Add(addon))
            .with_description(resource.tag)
            .with_note(note)
    }
}

pub async fn find(
    ctx: &AppContext,
    request: &FindRequest,
    written: Option<AddonSource>,
) -> Result<Vec<SearchResult>> {
    let client = ctx.spiget();

    if let Some(AddonSource::Spigot(SpigotAddon { resource, version })) = written {
        let named = find_resource(&client, &resource).await.into_diagnostic()?;

        return Ok(vec![found_resource(&client, named, version)]);
    }

    let resources = client
        .search(request.text.trim(), RESULTS)
        .await
        .into_diagnostic()?;

    Ok(resources
        .into_iter()
        .filter(|resource| !resource.premium)
        .map(|resource| found_resource(&client, resource, None))
        .collect())
}
