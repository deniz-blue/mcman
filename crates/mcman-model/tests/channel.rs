use mcman_model::manifest::Manifest;

fn channel_complaints(channel: &str) -> Vec<String> {
    let text = format!("use modrinth \"sodium\" channel=\"{channel}\"\n");

    Manifest::read_text(&text)
        .errors
        .iter()
        .map(|error| error.message.clone())
        .filter(|message| message.contains("channel"))
        .collect()
}

#[test]
fn the_normal_channel_is_called_release() {
    assert_eq!(channel_complaints("release"), [""; 0]);
    assert_eq!(
        channel_complaints("stable"),
        ["unknown channel `stable`, expected `release`, `beta` or `alpha`"]
    );
}
