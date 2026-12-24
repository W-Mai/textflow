use super::*;

#[test]
fn archive_has_local_and_central_records() {
    let bytes = zip(&[ArchiveFile {
        path: "src/main.rs".into(),
        content: "fn main() {}".into(),
    }])
    .unwrap();
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    assert!(bytes.windows(4).any(|part| part == b"PK\x01\x02"));
    assert!(bytes.windows(4).any(|part| part == b"PK\x05\x06"));
}

#[test]
fn unsafe_paths_are_rejected() {
    assert!(zip(&[ArchiveFile {
        path: "../bad".into(),
        content: String::new()
    }])
    .is_err());
}
