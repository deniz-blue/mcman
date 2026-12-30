use expect_test::expect;
use mcman_editing::{additions::plan_modrinth, candidate::Candidate, open::open_pack};
use mcman_io::checksum::ChecksumAlgorithm;
use mcman_kdl::{Errors, KdlMaybeRead, KdlNode};
use mcman_model::addons::{channel::Channel, modrinth::ModrinthAddon, Addon, AddonSource};
use mcman_model::project_kind::ProjectKind;
use mcman_ops::convert::pack_file::pack_at;
use mcman_test_support::{fake_server::FakeServer, scratch_project::ScratchProject};
use serde_json::{json, Value};

fn written(line: &str) -> Addon {
    format!("use {line}")
        .parse::<KdlNode>()
        .ok()
        .and_then(|node| Addon::read(&node, &mut Errors::default()))
        .expect("an addon")
}

fn found(line: &str) -> Candidate {
    Candidate::from(written(line).source)
}

fn asked(id: &str) -> ModrinthAddon {
    match written(&format!("modrinth {id}")).source {
        AddonSource::Modrinth(addon) => addon,
        other => panic!("{other:?}"),
    }
}

fn modrinth(id: &str, slug: &str) -> Candidate {
    Candidate {
        slug: Some(slug.to_owned()),
        ..found(&format!("modrinth {id}"))
    }
}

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
    let header = open_pack(file).expect("opens").document.header();
    let plan = |present: Vec<Addon>| {
        let (context, header) = (&context, &header);

        async move {
            let veinminer = asked("veinminer");

            plan_modrinth(context, header, ProjectKind::Mod, &veinminer, &present).await
        }
    };

    let planned = plan(Vec::new()).await.expect("planned");

    let added: Vec<&str> = planned
        .iter()
        .flatten()
        .map(|addon| addon.name.as_str())
        .collect();
    assert_eq!(added, ["veinminer", "fabric-language-kotlin", "fabric-api"]);
    let on_the_client = written("modrinth MINER001 meta:side=client");
    assert_eq!(plan(vec![on_the_client]).await.expect("planned").len(), 3);
    let refused = plan(vec![written("modrinth MINER001")]).await.unwrap_err();
    assert_eq!(refused.to_string(), "it is already there");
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
    let header = open_pack(file).expect("opens").document.header();

    let planned = plan_modrinth(
        &context,
        &header,
        ProjectKind::Mod,
        &asked("veinminer"),
        &[],
    )
    .await
    .expect("planned");

    let first = planned.into_iter().flatten().next().expect("an addon");
    let AddonSource::Modrinth(added) = &first.source else {
        panic!("a Modrinth addon");
    };
    assert_eq!(
        (&added.version, added.channel),
        (&None, Some(Channel::Beta))
    );
}

#[test]
fn a_candidate_is_named_and_placed_by_its_source() {
    let candidates = [
        modrinth("P7dR8mSH", "fabric-api"),
        Candidate {
            listed_title: Some("X Mod".to_owned()),
            curseforge_project_id: Some(456),
            ..found("curseforge x-mod")
        },
        found("hangar ViaVersion"),
        Candidate {
            listed_title: Some("ProtocolLib".to_owned()),
            ..found("spigot 1997")
        },
        found("github \"EssentialsX/Essentials\""),
        found("maven org.slf4j slf4j-api"),
        found("download \"https://example.com/files/some-mod-1.0.jar\""),
        found("file \"files/options.txt\""),
        found("folder \"files/config\""),
        found("papermc paper"),
        found("fabric server"),
        found("neoforge client"),
        found("forge server"),
    ];

    let described: String = candidates
        .iter()
        .map(|candidate| {
            format!(
                "{} | {} | {:?} | {:?}\n",
                candidate.entry_name(),
                candidate.title(),
                candidate.install_folder(ProjectKind::Mod),
                candidate.side()
            )
        })
        .collect();

    expect![[r#"
        fabric-api | fabric-api | "mods" | None
        x-mod | X Mod | "mods" | None
        ViaVersion | ViaVersion | "plugins" | None
        1997 | ProtocolLib | "plugins" | None
        EssentialsX/Essentials | Essentials | "mods" | None
        org.slf4j:slf4j-api | slf4j-api | "mods" | None
        some-mod-1.0.jar | some-mod-1.0.jar | "mods" | None
        files/options.txt | files/options.txt | "" | None
        files/config | files/config | "" | None
        paper | paper | "" | Some(Server)
        server | Fabric server | "" | None
        client | NeoForge client | "" | None
        server | Forge server | "" | None
    "#]]
    .assert_eq(&described);
}
