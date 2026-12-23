const GUIDES: [(&str, &str, &str); 4] = [
    (
        "use/curseforge",
        "Set up a CurseForge API key",
        "/guides/curseforge",
    ),
    (
        "target/packwiz",
        "Give players updates with packwiz",
        "/guides/packwiz",
    ),
    (
        "target/packweave",
        "Give players updates with packweave",
        "/guides/packweave",
    ),
    (
        "target/unsup",
        "Give players updates with unsup",
        "/guides/unsup",
    ),
];

pub fn guide_of(page_key: &str) -> Option<String> {
    GUIDES
        .iter()
        .find(|(key, _, _)| *key == page_key)
        .map(|(_, text, link)| format!("[{text}]({link})"))
}

pub fn node_link(node: &str) -> String {
    let page = match node {
        "use" | "target" | "platform" | "include" => format!("{node}/"),
        other => other.to_owned(),
    };

    format!("[`{node}`](/reference/{page})")
}
