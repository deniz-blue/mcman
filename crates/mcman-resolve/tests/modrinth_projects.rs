use std::thread;

use mcman_api::modrinth::{ModrinthClient, ModrinthProjectId};
use mcman_resolve::modrinth_projects::ModrinthProjects;
use mcman_test_support::scratch_project::ScratchProject;
use tiny_http::{Response, Server};

const SODIUM: &str = r#"[{"id":"AANobbMI","slug":"sodium","title":"Sodium","description":"","client_side":"required","server_side":"unsupported","game_versions":[],"loaders":[],"versions":[]}]"#;

#[tokio::test]
async fn a_project_is_found_by_its_slug_and_by_its_id() {
    let server = Server::http("127.0.0.1:0").expect("a free port");
    let address = format!("http://{}", server.server_addr());
    thread::spawn(move || {
        if let Ok(request) = server.recv() {
            let _ = request.respond(Response::from_string(SODIUM));
        }
    });

    let scratch = ScratchProject::new("");
    let client = ModrinthClient::with_base_url(scratch.context().await.http, address);
    let projects = ModrinthProjects::default();

    for asked in ["sodium", "AANobbMI", "sodium"] {
        let found = projects
            .project(&client, &ModrinthProjectId(asked.to_owned()))
            .await
            .unwrap();

        assert_eq!(found.map(|found| found.title).as_deref(), Some("Sodium"));
    }
}
