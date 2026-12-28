mod common;

use common::http;
use mcman_api::hangar::{HangarClient, HangarPlatform};

const MINECRAFT: &str = "1.21.1";

#[tokio::test]
#[ignore = "requests hangar.papermc.io"]
async fn hangar_latest_release_and_the_same_version_by_name() {
    let client = HangarClient::new(http());
    let latest = client
        .latest_release("ViaVersion", HangarPlatform::Paper, Some(MINECRAFT))
        .await
        .unwrap()
        .unwrap()
        .result
        .remove(0);

    let named = client
        .version("ViaVersion", &latest.name)
        .await
        .unwrap()
        .unwrap();

    let download = &named.downloads[&HangarPlatform::Paper];
    assert!(download.download_url.is_some() && download.file_info.is_some());
}
