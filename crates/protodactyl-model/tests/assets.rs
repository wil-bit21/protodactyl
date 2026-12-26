use std::collections::BTreeMap;

use protodactyl_model::schema::{FileKind, schema_for};
use protodactyl_model::{Assets, DiskAssets, MemoryAssets, Node, to_canonical_bytes};

#[test]
fn disk_assets_refuse_escaping_paths() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("assets/icons")).unwrap();
    std::fs::write(d.path().join("assets/icons/x.svg"), b"<svg/>").unwrap();
    let a = DiskAssets::new(d.path().to_path_buf());
    assert_eq!(a.read("assets/icons/x.svg").unwrap(), b"<svg/>");
    assert!(a.read("../secret").is_none());
    assert!(a.read("C:/x").is_none());
    assert!(a.read("/etc/passwd").is_none());
    assert!(a.read("assets//x.svg").is_none());
    assert!(a.read("assets\\icons\\x.svg").is_none());
    assert!(a.read("assets/icons/missing.svg").is_none());
}

#[test]
fn memory_assets_read_by_key() {
    let mut m = BTreeMap::new();
    m.insert("assets/a.png".to_string(), vec![1u8, 2, 3]);
    let a = MemoryAssets::new(m);
    assert_eq!(a.read("assets/a.png").unwrap(), vec![1u8, 2, 3]);
    assert!(a.read("assets/b.png").is_none());
}

#[test]
fn slot_round_trips_and_is_in_schema() {
    let n: Node =
        serde_json::from_str(r#"{"id":"leading-icon","type":"icon","slot":"leading"}"#).unwrap();
    assert_eq!(n.slot.as_deref(), Some("leading"));
    assert!(
        String::from_utf8(to_canonical_bytes(&n))
            .unwrap()
            .contains("\"slot\": \"leading\"")
    );
    assert!(
        schema_for(FileKind::Screen)
            .to_string()
            .contains("\"slot\"")
    );
}
