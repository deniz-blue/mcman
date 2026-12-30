use expect_test::expect;
use mcman_edit::{entry_name, InsertionPoint};
use mcman_editing::{
    additions::{plan_addition, title_of, PlannedAddons},
    open::open_pack,
};
use mcman_io::checksum::ChecksumAlgorithm;
use mcman_kdl::{Errors, KdlMaybeRead, KdlNode};
use mcman_model::addons::{channel::Channel, Addon, AddonSource};
use mcman_model::project_kind::ProjectKind;
use mcman_ops::convert::pack_file::pack_at;
use mcman_resolve::context::AppContext;
use mcman_test_support::{fake_server::FakeServer, scratch_project::ScratchProject};
use miette::Result;
use serde_json::{json, Value};

fn addon(line: &str) -> AddonSource {
    format!("use {line}")
        .parse::<KdlNode>()
        .ok()
        .and_then(|node| Addon::read(&node, &mut Errors::default()))
        .map(|addon| addon.source)
        .expect("an addon")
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

async fn plan_into(
    scratch: &ScratchProject,
    context: &AppContext,
    mods: &str,
) -> Result<PlannedAddons> {
    let manifest =
        format!("platform minecraft version=\"1.21.1\"\nplatform fabric\ndir mods {{\n{mods}}}\n");
    std::fs::write(scratch.path("mcman.kdl"), manifest).unwrap();
    let file = pack_at(&scratch.path("")).expect("a pack");
    let pack = open_pack(file).expect("opens");

    plan_addition(
        context,
        pack.document.as_ref(),
        &addon("modrinth veinminer"),
        &InsertionPoint::End,
        ProjectKind::Mod,
    )
    .await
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
    let planned = plan_into(&scratch, &context, "").await.expect("planned");

    let added: Vec<String> = planned
        .iter()
        .flatten()
        .map(|addon| addon.source.name())
        .collect();
    assert_eq!(added, ["veinminer", "fabric-language-kotlin", "fabric-api"]);
    let on_the_client = "\tuse modrinth MINER001 meta:side=client\n";
    let planned = plan_into(&scratch, &context, on_the_client).await;
    assert_eq!(planned.expect("planned").len(), 3);
    let on_both = plan_into(&scratch, &context, "\tuse modrinth MINER001\n").await;
    assert_eq!(on_both.unwrap_err().to_string(), "it is already there");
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

    let planned = plan_into(&scratch, &context, "").await.expect("planned");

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
fn an_addon_is_named_and_placed_by_its_source() {
    let described: String = [
        "modrinth fabric-api",
        "curseforge x-mod",
        "hangar ViaVersion",
        "spigot 1997",
        "github \"EssentialsX/Essentials\"",
        "maven org.slf4j slf4j-api",
        "download \"https://example.com/files/some-mod-1.0.jar\"",
        "file \"files/options.txt\"",
        "folder \"files/config\"",
        "papermc paper",
        "fabric server",
        "neoforge client",
        "forge server",
    ]
    .iter()
    .map(|line| addon(line))
    .map(|addon| {
        format!(
            "{} | {} | {:?} | {:?}\n",
            entry_name(&addon),
            title_of(&addon),
            ProjectKind::Mod.install_folder(addon.kind()),
            addon.kind().runs_only_on()
        )
    })
    .collect();

    expect![[r#"
        fabric-api | fabric-api | "mods" | None
        x-mod | x-mod | "mods" | None
        ViaVersion | ViaVersion | "plugins" | None
        1997 | 1997 | "plugins" | None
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
