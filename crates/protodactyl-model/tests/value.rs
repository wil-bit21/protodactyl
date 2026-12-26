use protodactyl_model::{Color, ColorValue, Dim, ErrorCode, ImageFit, Paint, SizeValue, TokenRef};

#[test]
fn color_hex_round_trip() {
    assert_eq!(
        Color::parse_hex("#2563eb").unwrap(),
        Color {
            r: 37,
            g: 99,
            b: 235,
            a: 255
        }
    );
    assert_eq!(Color::parse_hex("#FFF").unwrap().to_hex(), "#FFFFFF");
    assert_eq!(Color::parse_hex("#00000080").unwrap().to_hex(), "#00000080");
    assert_eq!(
        Color::parse_hex("#12").unwrap_err().code,
        ErrorCode::InvalidValue
    );
}

#[test]
fn token_ref_parses_braced_path() {
    assert_eq!(
        TokenRef::parse("{color.primary}").unwrap().path(),
        "color.primary"
    );
    assert_eq!(TokenRef::parse("{space.2}").unwrap().path(), "space.2");
    assert!(TokenRef::parse("color.primary").is_err());
    assert!(TokenRef::parse("{Color}").is_err());
}

#[test]
fn dims_serialize_whole_numbers_as_integers() {
    assert_eq!(serde_json::to_string(&Dim::Px(8.0)).unwrap(), "8");
    assert_eq!(serde_json::to_string(&Dim::Px(2.5)).unwrap(), "2.5");
    assert_eq!(
        serde_json::from_str::<Dim>("\"{space.sm}\"").unwrap(),
        Dim::Token(TokenRef::parse("{space.sm}").unwrap())
    );
}

#[test]
fn size_value_keywords() {
    assert_eq!(
        serde_json::from_str::<SizeValue>("\"fill\"").unwrap(),
        SizeValue::Fill
    );
    assert_eq!(
        serde_json::from_str::<SizeValue>("\"hug\"").unwrap(),
        SizeValue::Hug
    );
    assert_eq!(
        serde_json::from_str::<SizeValue>("48").unwrap(),
        SizeValue::Px(48.0)
    );
    assert!(serde_json::from_str::<SizeValue>("\"wide\"").is_err());
}

#[test]
fn size_value_serializes() {
    assert_eq!(serde_json::to_string(&SizeValue::Px(48.0)).unwrap(), "48");
    assert_eq!(serde_json::to_string(&SizeValue::Hug).unwrap(), "\"hug\"");
    assert_eq!(serde_json::to_string(&SizeValue::Fill).unwrap(), "\"fill\"");
}

#[test]
fn paint_forms() {
    assert!(matches!(
        serde_json::from_str::<Paint>("\"{color.primary}\"").unwrap(),
        Paint::Color(ColorValue::Token(_))
    ));
    assert!(matches!(
        serde_json::from_str::<Paint>("\"#FFFFFF\"").unwrap(),
        Paint::Color(ColorValue::Hex(_))
    ));
    let g: Paint = serde_json::from_str(
        r##"{"type":"linear","angle":90,"stops":[{"at":0,"color":"#000"},{"at":1,"color":"{color.primary}"}]}"##,
    )
    .unwrap();
    assert!(matches!(g, Paint::Linear { .. }));
}

#[test]
fn paint_serializes_numbers_and_defaults_image_fit() {
    let g: Paint = serde_json::from_str(
        r##"{"type":"linear","angle":90.0,"stops":[{"at":0.0,"color":"#000"},{"at":0.5,"color":"#FFF"}]}"##,
    )
    .unwrap();
    assert_eq!(
        serde_json::to_string(&g).unwrap(),
        r##"{"type":"linear","angle":90,"stops":[{"at":0,"color":"#000000"},{"at":0.5,"color":"#FFFFFF"}]}"##
    );
    let i: Paint = serde_json::from_str(r#"{"type":"image","src":"a.png"}"#).unwrap();
    assert_eq!(
        i,
        Paint::Image {
            src: "a.png".to_string(),
            fit: ImageFit::Cover
        }
    );
    assert_eq!(
        serde_json::to_string(&i).unwrap(),
        r#"{"type":"image","src":"a.png","fit":"cover"}"#
    );
}

#[test]
fn paint_rejects_unknown_forms() {
    assert!(serde_json::from_str::<Paint>(r#"{"type":"conic"}"#).is_err());
    assert!(serde_json::from_str::<Paint>("12").is_err());
    assert!(serde_json::from_str::<Paint>("\"red\"").is_err());
}

#[test]
fn dim_errors_name_the_value_and_accepted_forms() {
    for bad in ["\"{Bad}\"", "\"wide\""] {
        let msg = serde_json::from_str::<Dim>(bad).unwrap_err().to_string();
        assert!(msg.contains(&bad[1..bad.len() - 1]), "{msg}");
        assert!(msg.contains("a number or a token like"), "{msg}");
    }
}
