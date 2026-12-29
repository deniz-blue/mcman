mod common;

use common::{fake_server::FakeServer, ScratchProject};
use mcman_io::checksum::ChecksumAlgorithm;
use mcman_model::addons::{channel::Channel, AddonSource};
use mcman_ops::editing::{
    open_pack, pack_at, plan_addition, AdditionRequest, Candidate, Present, ProjectKind,
};
use serde_json::{json, Value};

fn leaked(body: &Value) -> &'static str {
    Box::leak(body.to_string().into_boxed_str())
}

fn project(id: &str, slug: &str) -> Value {
    json!({
        "id": id, "slug": slug, "title": slug, "description": "",
        "client_side": "required", "server_side": "required",
        "game_versions": [], "loaders": [], "versions": [],
    })
}

fn versions(project: &str, requires: &[&str]) -> Value {
    let dependencies: Vec<Value> = requires
        .iter()
        .map(|id| json!({ "project_id": id, "dependency_type": "required" }))
        .collect();

    json!([{
        "id": format!("{project}v"), "project_id": project, "name": "1", "version_number": "1",
        "version_type": "release", "date_published": "2026-01-01T00:00:00Z",
        "game_versions": ["1.21.1"], "loaders": ["fabric"], "dependencies": dependencies,
        "files": [{
            "url": "https://example.com/a.jar", "filename": format!("{project}.jar"),
            "primary": true, "size": 1,
            "hashes": {
                "sha1": ChecksumAlgorithm::Sha1.digest(b"a"),
                "sha512": ChecksumAlgorithm::Sha512.digest(b"a"),
            },
        }],
    }])
}

#[tokio::test]
async fn adding_a_mod_adds_what_it_requires_and_what_that_requires() {
    let server = FakeServer::start([
        (
            "/v2/projects",
            leaked(&json!([
                project("MINER001", "veinminer"),
                project("FABRIC01", "fabric-api"),
                project("KOTLIN01", "fabric-language-kotlin"),
            ])),
        ),
        (
            "/v2/project/MINER001/version",
            leaked(&versions("MINER001", &["KOTLIN01"])),
        ),
        (
            "/v2/project/KOTLIN01/version",
            leaked(&versions("KOTLIN01", &["FABRIC01"])),
        ),
        (
            "/v2/project/FABRIC01/version",
            leaked(&versions("FABRIC01", &[])),
        ),
    ]);
    let scratch = ScratchProject::new(
        "platform minecraft version=\"1.21.1\"\nplatform fabric\ndir mods {\n}\n",
    );
    let mut context = scratch.context().await;
    context.api_urls.modrinth = server.url.clone();
    let file = pack_at(&scratch.path("")).expect("a pack");
    let request = AdditionRequest {
        header: open_pack(file).expect("opens").document.header(),
        kind: ProjectKind::Mod,
        candidate: Candidate::Modrinth {
            project: "veinminer".to_owned(),
            slug: "veinminer".to_owned(),
            version: None,
        },
        present: Present::default(),
        manifest: scratch.path("mcman.kdl"),
        listed_checksums: &[],
    };

    let addition = plan_addition(&context, &request).await.expect("planned");

    let added: Vec<&str> = addition
        .addons
        .iter()
        .map(|addon| addon.name.as_str())
        .collect();
    assert_eq!(added, ["veinminer", "fabric-language-kotlin", "fabric-api"]);
}

#[tokio::test]
async fn a_mod_with_only_betas_is_added_with_the_beta_channel() {
    let mut only_beta = versions("MINER001", &[]);
    only_beta[0]["version_type"] = json!("beta");
    let server = FakeServer::start([
        (
            "/v2/projects",
            leaked(&json!([project("MINER001", "veinminer")])),
        ),
        ("/v2/project/MINER001/version", leaked(&only_beta)),
    ]);
    let scratch = ScratchProject::new(
        "platform minecraft version=\"1.21.1\"\nplatform fabric\ndir mods {\n}\n",
    );
    let mut context = scratch.context().await;
    context.api_urls.modrinth = server.url.clone();
    let file = pack_at(&scratch.path("")).expect("a pack");
    let request = AdditionRequest {
        header: open_pack(file).expect("opens").document.header(),
        kind: ProjectKind::Mod,
        candidate: Candidate::Modrinth {
            project: "veinminer".to_owned(),
            slug: "veinminer".to_owned(),
            version: None,
        },
        present: Present::default(),
        manifest: scratch.path("mcman.kdl"),
        listed_checksums: &[],
    };

    let addition = plan_addition(&context, &request).await.expect("planned");

    let AddonSource::Modrinth(added) = &addition.addons[0].source else {
        panic!("a Modrinth addon");
    };
    assert_eq!(
        (&added.version, added.channel),
        (&None, Some(Channel::Beta))
    );
}
