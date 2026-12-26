use protodactyl_model::{ErrorCode, ProtodactylError};

#[test]
fn error_codes_map_to_exit_codes() {
    assert_eq!(ErrorCode::Usage.exit_code(), 1);
    assert_eq!(ErrorCode::NoProject.exit_code(), 1);
    assert_eq!(ErrorCode::NodeNotFound.exit_code(), 2);
    assert_eq!(ErrorCode::ValidationFailed.exit_code(), 2);
    assert_eq!(ErrorCode::RevConflict.exit_code(), 5);
    assert_eq!(ErrorCode::Io.exit_code(), 10);
}

#[test]
fn error_code_serializes_screaming_snake() {
    assert_eq!(
        serde_json::to_string(&ErrorCode::NodeNotFound).unwrap(),
        "\"NODE_NOT_FOUND\""
    );
}

#[test]
fn error_serializes_with_optional_fields() {
    let e = ProtodactylError::new(ErrorCode::Usage, "bad").with_hint("try again");
    let v = serde_json::to_value(&e).unwrap();
    assert_eq!(v["code"], "USAGE");
    assert_eq!(v["message"], "bad");
    assert_eq!(v["hint"], "try again");
    assert!(v.get("details").is_none());
    assert_eq!(e.to_string(), "bad");
}
