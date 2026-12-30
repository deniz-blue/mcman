use mcman_model::{addons::github::RepositoryName, manifest::Manifest};

#[test]
fn a_repository_is_an_owner_and_a_name_github_allows() {
    for accepted in ["deniz-blue/my.pack", "a_b/c-d", "owner/..x"] {
        let read = accepted
            .parse::<RepositoryName>()
            .map(|name| name.to_string());

        assert_eq!(read.as_deref(), Ok(accepted), "{accepted}");
    }
    for refused in [
        "my org/tool",
        "../tool",
        "owner/tool?x",
        "\u{fc}nicode/tool",
        "./x",
        "x/..",
        "/x",
        "x/",
        "pack",
        "a/b/c",
        "",
    ] {
        assert!(refused.parse::<RepositoryName>().is_err(), "{refused}");
    }
}

#[test]
fn a_manifest_names_the_repository_it_refuses() {
    let errors = Manifest::read_text("use github \"my org/tool\"\n").errors;
    let messages: Vec<&str> = errors.iter().map(|error| error.message.as_str()).collect();
    let refused = "`my org/tool` is not a GitHub repository: write `owner/name`, using only letters, digits, `-`, `_` and `.`";

    assert!(messages.contains(&refused), "{messages:?}");
}
