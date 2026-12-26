const GUIDES: [(&str, &str, &str); 4] = [
    (
        "use/curseforge",
        "Set up a CurseForge API key",
        "/guide/going-further/curseforge",
    ),
    (
        "target/packwiz",
        "Give players updates with packwiz",
        "/guide/going-further/sharing-a-pack#packwiz",
    ),
    (
        "target/packweave",
        "Give players updates with packweave",
        "/guide/going-further/sharing-a-pack#packweave",
    ),
    (
        "target/unsup",
        "Give players updates with unsup",
        "/guide/going-further/sharing-a-pack#unsup",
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
