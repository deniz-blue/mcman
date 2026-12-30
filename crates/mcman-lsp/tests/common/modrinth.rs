use std::thread;

use serde_json::{json, Value};
use tiny_http::{Response, Server};
use url::Url;

const SODIUM: &str = "SodiumId";
const FABRIC_API: &str = "FabApiId";
const NIGHTLY: &str = "NightlyI";

pub fn serve() -> String {
    let server = Server::http("127.0.0.1:0").expect("a free port");
    let address = format!("http://{}", server.server_addr());

    thread::spawn(move || {
        for request in server.incoming_requests() {
            let response = match answer(request.url()) {
                Some(found) => Response::from_string(found.to_string()),
                None => Response::from_string("{}").with_status_code(404),
            };
            let _ = request.respond(response);
        }
    });

    address
}

fn answer(path: &str) -> Option<Value> {
    let url = Url::parse("http://fake").ok()?.join(path).ok()?;
    let asked = list_in(&url, "ids");
    let parts: Vec<&str> = url.path_segments()?.collect();

    match parts.as_slice() {
        ["v2", "search"] => Some(json!({ "hits": projects().map(|project| hit(&project)) })),
        ["v2", "projects"] => Some(
            projects()
                .into_iter()
                .filter(|found| asked.iter().any(|name| is_called(found, name)))
                .collect(),
        ),
        ["v2", "versions"] => Some(
            versions()
                .into_iter()
                .filter(|found| asked.iter().any(|id| found["id"] == *id))
                .collect(),
        ),
        ["v2", "project", name] => project(name).map(details),
        ["v2", "project", name, "version"] => {
            let found = project(name)?;
            let loaders = list_in(&url, "loaders");

            Some(
                versions()
                    .into_iter()
                    .filter(|version| version["project_id"] == found["id"])
                    .filter(|version| is_for_one_of(version, &loaders))
                    .collect(),
            )
        }
        _ => None,
    }
}

fn list_in(url: &Url, parameter: &str) -> Vec<String> {
    url.query_pairs()
        .find(|(name, _)| name == parameter)
        .and_then(|(_, list)| serde_json::from_str(&list).ok())
        .unwrap_or_default()
}

fn is_for_one_of(version: &Value, loaders: &[String]) -> bool {
    let made_for = version["loaders"].as_array().into_iter().flatten();

    loaders.is_empty()
        || made_for
            .filter_map(Value::as_str)
            .any(|loader| loaders.iter().any(|wanted| wanted == loader))
}

fn is_called(project: &Value, name: &str) -> bool {
    project["id"] == name || project["slug"] == name
}

fn project(name: &str) -> Option<Value> {
    projects().into_iter().find(|found| is_called(found, name))
}

fn projects() -> [Value; 3] {
    [
        (SODIUM, "sodium", "Sodium", "A rendering engine"),
        (FABRIC_API, "fabric-api", "Fabric API", "Hooks for mods"),
        (NIGHTLY, "nightly", "Nightly", "Only betas so far"),
    ]
    .map(|(id, slug, title, description)| {
        json!({
            "id": id, "slug": slug, "title": title, "description": description,
            "client_side": "required", "server_side": "unsupported",
            "game_versions": [], "loaders": [], "versions": [],
        })
    })
}

fn details(mut project: Value) -> Value {
    let more = json!({
        "project_type": "mod", "body": "", "categories": [],
        "license": { "id": "MIT", "name": "MIT", "url": null },
        "icon_url": null, "downloads": 1, "followers": 1,
        "source_url": null, "issues_url": null, "wiki_url": null, "discord_url": null,
    });

    if let (Some(project), Some(more)) = (project.as_object_mut(), more.as_object()) {
        project.extend(more.clone());
    }

    project
}

fn hit(project: &Value) -> Value {
    json!({
        "project_id": project["id"], "slug": project["slug"], "title": project["title"],
        "description": project["description"], "downloads": 1,
    })
}

fn versions() -> Vec<Value> {
    let needs_fabric_api = json!([{
        "project_id": FABRIC_API, "version_id": null, "file_name": null,
        "dependency_type": "required",
    }]);
    let version = |id: &str, project: &str, number: &str, date: &str, needs: &Value| {
        json!({
            "id": id, "project_id": project, "name": number, "version_number": number,
            "version_type": "release", "date_published": format!("{date}T00:00:00Z"),
            "game_versions": ["1.21.1"], "loaders": ["fabric"], "dependencies": needs,
            "files": [{
                "url": format!("https://cdn.invalid/{number}.jar"),
                "filename": format!("{number}.jar"), "primary": true, "size": 1,
                "hashes": { "sha1": "0".repeat(40), "sha512": "0".repeat(128) },
            }],
        })
    };

    let mut beta = version("NightBe1", NIGHTLY, "1.0-beta", "2026-09-01", &json!([]));
    beta["version_type"] = json!("beta");

    vec![
        beta,
        version(
            "NewSod15",
            SODIUM,
            "0.8.15",
            "2026-12-08",
            &needs_fabric_api,
        ),
        version(
            "OldSod13",
            SODIUM,
            "0.8.13",
            "2026-08-28",
            &needs_fabric_api,
        ),
        version("FapiVer1", FABRIC_API, "0.110.0", "2026-10-01", &json!([])),
    ]
}
