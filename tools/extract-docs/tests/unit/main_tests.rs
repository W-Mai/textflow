use super::*;

#[test]
fn root_reexports_keep_their_definition_source() {
    let root = find_root().unwrap();
    let docs = build_docs(&root).unwrap();
    let root_items = &docs.modules[0].items;
    for (name, source) in [
        ("Line", "src/line.rs"),
        ("LayoutScratch", "src/layout.rs"),
        ("Alignment", "src/layout.rs"),
    ] {
        let item = root_items
            .iter()
            .find(|item| item.name == name)
            .expect("root re-export");
        assert_eq!(item.source.as_deref(), Some(source));
    }
}

#[test]
fn manifest_features_include_new_script() {
    let root = find_root().unwrap();
    let features = build_features(&root).unwrap();
    assert!(features
        .features
        .iter()
        .any(|item| item.name == "script-devanagari"));
}
