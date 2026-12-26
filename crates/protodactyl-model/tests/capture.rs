use protodactyl_model::capture::{CAPTURE_SCHEMA, Capture, CaptureSource, StyleSource, SystemUi};
use protodactyl_model::schema::{FileKind, schema_for};
use protodactyl_model::{Color, ErrorCode, from_json_bytes, to_canonical_bytes};
use serde_json::Value;

const SRC: &str = include_str!("data/spec-example.capture.json");

#[test]
fn spec_example_round_trips() {
    let parsed: Capture = serde_json::from_str(SRC).unwrap();
    assert_eq!(parsed.schema, CAPTURE_SCHEMA);
    assert_eq!(parsed.source, CaptureSource::FlutterHost);
    assert_eq!(parsed.system_ui, SystemUi::Excluded);
    assert_eq!(parsed.elements[0].bounds, Some([24.0, 819.0, 364.0, 48.0]));
    assert_eq!(
        parsed.elements[0].style.background,
        Some(Color::parse_hex("#2563EB").unwrap())
    );
    assert_eq!(parsed.elements[0].style_source, StyleSource::Exact);
    assert!(parsed.elements[0].visible);
    assert_eq!(
        parsed.elements[0].children[0].text.as_deref(),
        Some("Sign in")
    );

    let written = serde_json::to_value(&parsed).unwrap();
    assert_eq!(written, serde_json::from_str::<Value>(SRC).unwrap());
    assert!(written["elements"][0]["id"] == "submit");
    assert!(written["elements"][0]["text"].is_null());
    assert!(written["elements"][0]["children"][0]["id"].is_null());
    assert!(written["elements"][0].get("visible").is_none());

    let bytes = to_canonical_bytes(&parsed);
    let again: Capture = from_json_bytes(&bytes, "capture.json").unwrap();
    assert_eq!(again, parsed);
    assert_eq!(to_canonical_bytes(&again), bytes);
    assert_eq!(
        String::from_utf8(bytes).unwrap(),
        include_str!("data/spec-example.canonical.json")
    );
}

#[test]
fn invisible_elements_keep_the_flag() {
    let mut parsed: Capture = serde_json::from_str(SRC).unwrap();
    parsed.elements[0].visible = false;
    let written = serde_json::to_value(&parsed).unwrap();
    assert_eq!(written["elements"][0]["visible"], false);
}

#[test]
fn capture_schema_names_the_contract() {
    let schema = schema_for(FileKind::Capture);
    assert!(schema.get("$schema").is_some());
    let text = schema.to_string();
    assert!(text.contains("nativeType") && text.contains("styleSource"));
    assert_eq!("capture".parse::<FileKind>().unwrap(), FileKind::Capture);

    let required = |value: &Value| -> Vec<String> {
        let mut names: Vec<String> = value["required"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        names.sort();
        names
    };
    assert_eq!(
        required(&schema),
        [
            "device", "elements", "schema", "screen", "source", "state", "systemUi", "viewport"
        ]
    );
    let element = &schema["$defs"]["Element"];
    assert_eq!(
        required(element),
        ["id", "nativeType", "role", "styleSource", "text"]
    );
    assert_eq!(
        element["properties"]["id"]["type"],
        serde_json::json!(["string", "null"])
    );
    assert_eq!(
        element["properties"]["text"]["type"],
        serde_json::json!(["string", "null"])
    );
    assert!(schema["$defs"]["CapturedStyle"].get("required").is_none());
}

#[test]
fn wrong_schema_is_a_parse_error_naming_the_file() {
    let wrong = SRC.replace("protodactyl.capture/1", "protodactyl.capture/2");
    let error = Capture::from_bytes(wrong.as_bytes(), "capture.json").unwrap_err();
    assert_eq!(error.code, ErrorCode::ParseError);
    assert!(error.message.contains("capture.json"));
    assert!(Capture::from_bytes(SRC.as_bytes(), "capture.json").is_ok());
}

#[test]
fn exit_codes_for_new_errors() {
    assert_eq!(ErrorCode::DiffsFound.exit_code(), 3);
    assert_eq!(ErrorCode::CaptureFailed.exit_code(), 4);
}

#[test]
fn capture_write_then_load_round_trips_and_creates_parents() {
    let parsed: Capture = serde_json::from_str(SRC).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested/deeper/capture.json");
    parsed.write(&path).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), to_canonical_bytes(&parsed));
    assert_eq!(Capture::load(&path).unwrap(), parsed);
    assert!(!dir.path().join("nested/deeper/capture.json.tmp").exists());
    parsed.write(&path).unwrap();
}

#[test]
fn capture_load_failures() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("capture.json");
    let error = Capture::load(&missing).unwrap_err();
    assert_eq!(error.code, ErrorCode::CaptureFailed);
    assert!(error.message.contains("capture.json"));

    std::fs::write(&missing, "{ not json").unwrap();
    let error = Capture::load(&missing).unwrap_err();
    assert_eq!(error.code, ErrorCode::CaptureFailed);
    assert!(error.message.contains("capture.json"));

    std::fs::write(
        &missing,
        SRC.replace("protodactyl.capture/1", "protodactyl.capture/2"),
    )
    .unwrap();
    let error = Capture::load(&missing).unwrap_err();
    assert_eq!(error.code, ErrorCode::ParseError);
    assert!(error.message.contains("capture.json"));
}
