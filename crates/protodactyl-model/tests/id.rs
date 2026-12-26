use protodactyl_model::{ErrorCode, NodeAddress, NodeId, ScreenRef};

#[test]
fn node_id_accepts_kebab_case() {
    for s in ["root", "sign-in-button", "h1", "a-2-b"] {
        assert!(NodeId::new(s).is_ok(), "{s}");
    }
}

#[test]
fn node_id_rejects_invalid() {
    for s in [
        "", "Root", "sign_in", "-a", "a-", "a--b", "a.b", "a/b", "日本",
    ] {
        assert_eq!(
            NodeId::new(s).unwrap_err().code,
            ErrorCode::InvalidId,
            "{s}"
        );
    }
}

#[test]
fn screen_ref_parses_optional_state() {
    let r = ScreenRef::parse("login@error").unwrap();
    assert_eq!(r.screen.as_str(), "login");
    assert_eq!(r.state.unwrap().as_str(), "error");
    assert!(ScreenRef::parse("login").unwrap().state.is_none());
    assert!(ScreenRef::parse("login@").is_err());
    assert!(ScreenRef::parse("@x").is_err());
}

#[test]
fn screen_ref_displays() {
    assert_eq!(
        ScreenRef::parse("login@error").unwrap().to_string(),
        "login@error"
    );
    assert_eq!(ScreenRef::parse("login").unwrap().to_string(), "login");
}

#[test]
fn node_address_parses_instance_path() {
    let a = NodeAddress::parse("login/submit.label").unwrap();
    assert_eq!(a.screen.as_str(), "login");
    let p: Vec<&str> = a.path.iter().map(|n| n.as_str()).collect();
    assert_eq!(p, ["submit", "label"]);
    assert_eq!(a.to_string(), "login/submit.label");
    for bad in ["login", "login/", "login/a..b", "Bad/x"] {
        assert!(NodeAddress::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn node_address_serde_is_string() {
    let a = NodeAddress::parse("login/submit.label").unwrap();
    let s = serde_json::to_string(&a).unwrap();
    assert_eq!(s, "\"login/submit.label\"");
    assert_eq!(serde_json::from_str::<NodeAddress>(&s).unwrap(), a);
}

#[test]
fn node_id_deserialize_validates() {
    assert!(serde_json::from_str::<NodeId>("\"Bad Id\"").is_err());
}
