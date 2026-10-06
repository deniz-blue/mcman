use kdl::KdlDocument;
use mcman::{
    addons::Addon,
    core::kdl::{Errors, KdlMaybeRead},
    platform::Platform,
    resolve::Satisfies,
};

fn read<T: KdlMaybeRead>(text: &str) -> T {
    let document: KdlDocument = text.parse().unwrap_or_else(|e| panic!("{text}: {e}"));
    T::read(&document.nodes()[0], &mut Errors::default())
        .unwrap_or_else(|| panic!("{text} should read"))
}

fn addon_satisfies(pinned: &str, request: &str) -> bool {
    read::<Addon>(&format!("use {pinned}")).satisfies(&read(&format!("use {request}")))
}

#[test]
fn a_pinned_addon_satisfies_the_requests_it_could_have_come_from() {
    let cases = [
        ("modrinth sodium version=\"0.6.0\"", "modrinth sodium", true),
        (
            "modrinth sodium version=\"0.6.0\"",
            "modrinth sodium version=latest",
            true,
        ),
        (
            "modrinth sodium version=\"0.6.0\"",
            "modrinth sodium version=\"0.6.0\"",
            true,
        ),
        (
            "modrinth sodium version=\"0.6.0\"",
            "modrinth sodium version=\"0.5.0\"",
            false,
        ),
        (
            "modrinth sodium version=\"0.6.0\"",
            "modrinth lithium",
            false,
        ),
        (
            "modrinth sodium version=\"0.6.0\"",
            "modrinth sodium version=beta",
            true,
        ),
        (
            "modrinth sodium version=\"0.6.0\"",
            "modrinth sodium version=alpha",
            true,
        ),
        (
            "modrinth sodium files=\"a.jar\"",
            "modrinth sodium files=\"b.jar\"",
            false,
        ),
        (
            "jenkins \"https://ci.example.com\" job=Foo build=\"12\" artifact=\"Foo-1.2.jar\"",
            "jenkins \"https://ci.example.com\" job=Foo artifact=\"Foo-*.jar\"",
            true,
        ),
        (
            "jenkins \"https://ci.example.com\" job=Foo build=\"12\" artifact=\"Foo-1.2.jar\"",
            "jenkins \"https://ci.example.com\" job=Foo artifact=\"Bar-*.jar\"",
            false,
        ),
        (
            "jenkins \"https://ci.example.com\" job=Foo build=\"12\" artifact=\"Foo-1.2.jar\"",
            "jenkins \"https://ci.example.com\" job=Foo build=\"13\"",
            false,
        ),
        (
            "download \"https://example.com/a.jar\"",
            "download \"https://example.com/b.jar\"",
            false,
        ),
    ];

    for (pinned, request, expected) in cases {
        assert_eq!(
            addon_satisfies(pinned, request),
            expected,
            "`{pinned}` satisfies `{request}`"
        );
    }
}

#[test]
fn a_pinned_platform_does_not_satisfy_another_platform_type() {
    let fabric: Platform = read("platform fabric loader=\"0.16.5\"");

    assert!(fabric.satisfies(&read("platform fabric loader=latest")));
    assert!(!fabric.satisfies(&read("platform quilt")));
}
