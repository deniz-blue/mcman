use mcman_api::{
    curseforge::{CurseForgeClass, CurseForgeReleaseType},
    modrinth::ModrinthProjectType,
    mojang::MojangVersionType,
};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Value};

fn read_and_written_back<T: DeserializeOwned + Serialize>(sent: Value) -> Value {
    let read: Vec<T> = serde_json::from_value(sent).unwrap();

    serde_json::to_value(read).unwrap()
}

#[test]
fn a_value_a_service_adds_later_is_read_and_written_back_as_it_came() {
    let kinds = json!(["mod", "resourcepack", "hologram"]);
    let versions = json!(["release", "old_alpha", "pending"]);
    let releases = json!([1, 3, 9]);
    let classes = json!([6, 4471, 17]);

    assert_eq!(
        read_and_written_back::<ModrinthProjectType>(kinds.clone()),
        kinds
    );
    assert_eq!(
        read_and_written_back::<MojangVersionType>(versions.clone()),
        versions
    );
    assert_eq!(
        read_and_written_back::<CurseForgeReleaseType>(releases.clone()),
        releases
    );
    assert_eq!(
        read_and_written_back::<CurseForgeClass>(classes.clone()),
        classes
    );
}
