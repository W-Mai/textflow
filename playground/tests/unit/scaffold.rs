use super::*;

#[test]
fn feature_closure_comes_from_manifest() {
    let features = closure(&["script-devanagari"]);
    for expected in [
        "script-devanagari",
        "complex-shaping",
        "shaping",
        "bidi",
        "unicode",
    ] {
        assert!(has(&features, expected));
    }
}

#[test]
fn generated_dependency_uses_release_version() {
    let files = files(&["alloc".into()]).unwrap();
    assert!(files[0]
        .content
        .contains(&format!("version = \"{CRATE_VERSION}\"")));
    assert!(!files[0].content.contains("git ="));
    assert!(files[2].content.contains(CRATE_VERSION));
    assert!(files[1].content.contains("layout_into"));
}
