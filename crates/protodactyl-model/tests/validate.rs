mod common;

use std::collections::BTreeMap;

use common::copy_fixture;
use protodactyl_model::validate::{DiagCode, Diagnostic, Severity, validate};
use protodactyl_model::{
    FontDecl, NodeAddress, NodeId, NodeKind, Override, OverrideOp, Project, State, Token,
    TokenType, TokenValue,
};
use serde_json::json;

fn diags(f: impl FnOnce(&mut Project)) -> Vec<Diagnostic> {
    let dir = copy_fixture("basic");
    let mut p = Project::load(dir.path()).unwrap();
    f(&mut p);
    validate(&p)
}

fn has(d: &[Diagnostic], code: DiagCode) -> bool {
    d.iter().any(|x| x.code == code)
}

fn find(d: &[Diagnostic], code: DiagCode) -> &Diagnostic {
    d.iter().find(|x| x.code == code).unwrap()
}

fn color(s: &str) -> protodactyl_model::Paint {
    serde_json::from_value(json!(s)).unwrap()
}

#[test]
fn clean_fixture_has_no_diagnostics() {
    assert!(diags(|_| {}).is_empty());
}

#[test]
fn vector_source_is_not_validated_as_an_asset() {
    let diagnostics = diags(|project| {
        let vector = project
            .screens
            .get_mut("login")
            .unwrap()
            .root
            .find_mut("title")
            .unwrap();
        vector.r#type = NodeKind::Vector;
        vector.src = Some("M 0 0 L 24 0 L 24 24 Z".into());
    });
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
}

#[test]
fn each_rule_fires() {
    assert!(has(
        &diags(|p| p
            .screens
            .get_mut("login")
            .unwrap()
            .root
            .find_mut("title")
            .unwrap()
            .fill = Some(color("{color.nope}"))),
        DiagCode::UnknownToken
    ));
    assert!(has(
        &diags(|p| {
            p.screens
                .get_mut("login")
                .unwrap()
                .root
                .find_mut("submit")
                .unwrap()
                .variant
                .insert("kind".into(), json!("huge"));
        }),
        DiagCode::UnknownVariantValue
    ));
    assert!(has(
        &diags(|p| p
            .screens
            .get_mut("login")
            .unwrap()
            .root
            .find_mut("title")
            .unwrap()
            .id = NodeId::new("email").unwrap()),
        DiagCode::DuplicateId
    ));
    assert!(has(
        &diags(|p| p.flows.links[0].to = Some("nowhere".into())),
        DiagCode::UnknownFlowTarget
    ));
    assert!(has(
        &diags(|p| p.screens.get_mut("login").unwrap().device = Some("nokia".into())),
        DiagCode::UnknownDevice
    ));
    assert!(has(
        &diags(|p| p
            .screens
            .get_mut("login")
            .unwrap()
            .states
            .get_mut("error")
            .unwrap()
            .overrides[0]
            .target = "ghost".into()),
        DiagCode::UnknownStateTarget
    ));
    assert!(has(
        &diags(|p| p
            .screens
            .get_mut("login")
            .unwrap()
            .root
            .find_mut("title")
            .unwrap()
            .src = Some("icons/x.svg".into())),
        DiagCode::UnknownAsset
    ));
    assert!(has(
        &diags(|p| p.manifest.schema = "protodactyl/2".into()),
        DiagCode::SchemaVersion
    ));
    assert!(has(
        &diags(|p| p.flows.schema = "protodactyl/2".into()),
        DiagCode::SchemaVersion
    ));
    assert!(has(
        &diags(|p| p.screens.get_mut("login").unwrap().schema = "x".into()),
        DiagCode::SchemaVersion
    ));
    assert!(has(
        &diags(|p| p.components.get_mut("button").unwrap().schema = "x".into()),
        DiagCode::SchemaVersion
    ));
    assert!(has(
        &diags(|p| p.screens.get_mut("login").unwrap().id = NodeId::new("other").unwrap()),
        DiagCode::ScreenIdMismatch
    ));
    assert!(has(
        &diags(|p| p.components.get_mut("button").unwrap().id = NodeId::new("other").unwrap()),
        DiagCode::ScreenIdMismatch
    ));
    assert!(has(
        &diags(|p| p
            .screens
            .get_mut("login")
            .unwrap()
            .root
            .find_mut("submit")
            .unwrap()
            .component = Some("ghost".into())),
        DiagCode::UnknownComponent
    ));
    assert!(has(
        &diags(|p| {
            p.screens
                .get_mut("login")
                .unwrap()
                .root
                .find_mut("submit")
                .unwrap()
                .variant
                .insert("size".into(), json!("big"));
        }),
        DiagCode::UnknownVariant
    ));
    assert!(has(
        &diags(|p| {
            p.screens
                .get_mut("login")
                .unwrap()
                .root
                .find_mut("submit")
                .unwrap()
                .props
                .insert("nope".into(), json!("x"));
        }),
        DiagCode::UnknownProp
    ));
    assert!(has(
        &diags(|p| p.screens.get_mut("login").unwrap().mode = Some("sepia".into())),
        DiagCode::UnknownMode
    ));
    assert!(has(
        &diags(|p| p.manifest.default_device = "nokia".into()),
        DiagCode::UnknownDevice
    ));
    assert!(has(
        &diags(|p| {
            p.screens
                .get_mut("login")
                .unwrap()
                .states
                .get_mut("error")
                .unwrap()
                .overrides[0]
                .set
                .insert("bogus".into(), json!(1));
        }),
        DiagCode::InvalidOverride
    ));
    assert!(has(
        &diags(|p| p.flows.links[0].from = NodeAddress::parse("login/ghost").unwrap()),
        DiagCode::UnknownFlowSource
    ));
    assert!(has(
        &diags(|p| p.flows.links[0].from = NodeAddress::parse("ghost/submit").unwrap()),
        DiagCode::UnknownFlowSource
    ));
    assert!(has(
        &diags(|p| p.flows.links[0].to = None),
        DiagCode::MissingFlowField
    ));
    assert!(has(
        &diags(|p| {
            p.flows.links[0].action = protodactyl_model::Action::OpenUrl;
            p.flows.links[0].to = None;
        }),
        DiagCode::MissingFlowField
    ));
    assert!(has(
        &diags(|p| {
            p.flows.links[0].action = protodactyl_model::Action::SetState;
            p.flows.links[0].to = None;
        }),
        DiagCode::MissingFlowField
    ));
    assert!(has(
        &diags(|p| p.flows.start = Some("nowhere".into())),
        DiagCode::UnknownFlowTarget
    ));
    assert!(has(
        &diags(|p| p
            .tokens
            .set(
                "color.half",
                Token {
                    kind: TokenType::Color,
                    value: TokenValue::PerMode(BTreeMap::from([(
                        "light".to_string(),
                        json!("#123456")
                    )]))
                }
            )
            .unwrap()),
        DiagCode::MissingModeValue
    ));
    assert!(has(
        &diags(|p| p.manifest.fonts.push(FontDecl {
            family: "Inter".into(),
            files: vec!["assets/fonts/Inter.ttf".into()]
        })),
        DiagCode::MissingFont
    ));
    assert!(has(
        &diags(|p| p
            .tokens
            .set(
                "color.alias",
                Token {
                    kind: TokenType::Color,
                    value: TokenValue::Single(json!("{color.nope}"))
                }
            )
            .unwrap()),
        DiagCode::UnknownToken
    ));
}

#[test]
fn negatives_do_not_fire() {
    assert!(
        diags(|p| p.flows.links[0].from = NodeAddress::parse("login/submit.label").unwrap())
            .is_empty()
    );
    assert!(diags(|p| p.flows.start = Some("home".into())).is_empty());
    assert!(diags(|p| p.flows.links[0].to = Some("login@error".into())).is_empty());
    assert!(diags(|p| p.screens.get_mut("login").unwrap().mode = Some("dark".into())).is_empty());
    assert!(
        diags(|p| {
            let path = p.design_dir().join("assets/icons");
            std::fs::create_dir_all(&path).unwrap();
            std::fs::write(path.join("x.svg"), "<svg/>").unwrap();
            p.screens
                .get_mut("login")
                .unwrap()
                .root
                .find_mut("title")
                .unwrap()
                .src = Some("icons/x.svg".into());
        })
        .is_empty()
    );
    assert!(
        diags(|p| {
            std::fs::write(p.design_dir().join("Inter.ttf"), "x").unwrap();
            p.manifest.fonts.push(FontDecl {
                family: "Inter".into(),
                files: vec!["Inter.ttf".into()],
            });
        })
        .is_empty()
    );
    assert!(
        diags(|p| p.screens.get_mut("login").unwrap().root.fill = Some(color("#123456")))
            .is_empty()
    );
    assert!(
        diags(|p| p
            .tokens
            .set(
                "color.alias",
                Token {
                    kind: TokenType::Color,
                    value: TokenValue::Single(json!("{color.primary}"))
                }
            )
            .unwrap())
        .is_empty()
    );
}

#[test]
fn flow_source_deeper_than_instance_must_exist_in_component() {
    let d = diags(|p| p.flows.links[0].from = NodeAddress::parse("login/submit.ghost").unwrap());
    let x = find(&d, DiagCode::UnknownFlowSource);
    assert_eq!(x.file, "flows.json");
    assert_eq!(x.at.as_deref(), Some("links[0].from"));
    assert_eq!(x.severity, Severity::Error);
}

#[test]
fn raw_value_matching_token_is_a_warning() {
    let d = diags(|p| p.screens.get_mut("login").unwrap().root.fill = Some(color("#FFFFFF")));
    let w = d
        .iter()
        .find(|x| x.code == DiagCode::RawValueHasToken)
        .unwrap();
    assert_eq!(w.severity, Severity::Warning);
    assert_eq!(w.file, "screens/login.json");
    assert_eq!(w.at.as_deref(), Some("root.fill"));
    assert_eq!(
        w.hint.as_deref(),
        Some("use \"{color.on-primary}\" or \"{color.surface}\"")
    );
}

#[test]
fn raw_value_comparison_ignores_case_and_short_form() {
    let d = diags(|p| p.screens.get_mut("login").unwrap().root.fill = Some(color("#fff")));
    assert!(has(&d, DiagCode::RawValueHasToken));
    let d = diags(|p| {
        p.screens
            .get_mut("login")
            .unwrap()
            .root
            .find_mut("title")
            .unwrap()
            .stroke =
            Some(serde_json::from_value(json!({"color": "#2563eb", "width": 1})).unwrap());
    });
    assert!(
        find(&d, DiagCode::RawValueHasToken)
            .hint
            .as_ref()
            .unwrap()
            .contains("{color.primary}")
    );
}

#[test]
fn missing_mode_value_is_a_warning() {
    let d = diags(|p| {
        p.tokens
            .set(
                "color.half",
                Token {
                    kind: TokenType::Color,
                    value: TokenValue::PerMode(BTreeMap::from([(
                        "light".to_string(),
                        json!("#123456"),
                    )])),
                },
            )
            .unwrap()
    });
    let w = find(&d, DiagCode::MissingModeValue);
    assert_eq!(w.severity, Severity::Warning);
    assert_eq!(w.file, "tokens.json");
    assert_eq!(w.at.as_deref(), Some("color.half"));
}

#[test]
fn token_refs_are_found_in_every_typed_field() {
    let d = diags(|p| {
        let n = p
            .screens
            .get_mut("login")
            .unwrap()
            .root
            .find_mut("title")
            .unwrap();
        n.fill = Some(serde_json::from_value(json!({"type": "linear", "angle": 0, "stops": [{"at": 0, "color": "{color.gone}"}]})).unwrap());
        n.effects = vec![serde_json::from_value(json!({"type": "drop-shadow", "x": 0, "y": 1, "blur": 2, "spread": 0, "color": "{color.shadow}"})).unwrap()];
        n.radius = Some(serde_json::from_value(json!("{radius.huge}")).unwrap());
        n.size = Some(
            serde_json::from_value(json!({"w": "{size.wide}", "minH": "{size.tall}"})).unwrap(),
        );
        n.layout = Some(
            serde_json::from_value(
                json!({"mode": "row", "gap": "{space.none}", "padding": [1, "{space.pad}", 1, 1]}),
            )
            .unwrap(),
        );
        n.style = Some(serde_json::from_value(json!("{type.nope}")).unwrap());
    });
    let ats: Vec<&str> = d
        .iter()
        .filter(|x| x.code == DiagCode::UnknownToken)
        .map(|x| x.at.as_deref().unwrap())
        .collect();
    for expected in [
        "title.fill.stops[0].color",
        "title.effects[0].color",
        "title.radius",
        "title.size.w",
        "title.size.minH",
        "title.layout.gap",
        "title.layout.padding[1]",
        "title.style",
    ] {
        assert!(ats.contains(&expected), "{expected} missing from {ats:?}");
    }
}

#[test]
fn free_form_strings_are_not_scanned_for_tokens() {
    let d = diags(|p| {
        let n = p
            .screens
            .get_mut("login")
            .unwrap()
            .root
            .find_mut("title")
            .unwrap();
        n.text = Some("{color.nope} and {props.nope}".into());
        n.notes = Some("{color.nope}".into());
    });
    assert!(d.is_empty());
}

#[test]
fn prop_bindings_in_components_must_be_declared() {
    let d = diags(|p| {
        p.components
            .get_mut("button")
            .unwrap()
            .base
            .find_mut("label")
            .unwrap()
            .text = Some("Go {props.nope}".into())
    });
    let x = find(&d, DiagCode::UnknownProp);
    assert_eq!(x.file, "components/button.json");
    assert_eq!(x.at.as_deref(), Some("label.text"));
    assert!(!has(&d, DiagCode::UnknownToken));
    assert!(
        diags(|p| p
            .components
            .get_mut("button")
            .unwrap()
            .base
            .find_mut("label")
            .unwrap()
            .text = Some("Go {props.label}".into()))
        .is_empty()
    );
}

#[test]
fn instances_inside_component_bases_are_checked() {
    let d = diags(|p| {
        let base = &mut p.components.get_mut("button").unwrap().base;
        base.find_mut("label").unwrap().component = Some("ghost".into());
        base.find_mut("label").unwrap().r#type = protodactyl_model::NodeKind::Instance;
    });
    let x = find(&d, DiagCode::UnknownComponent);
    assert_eq!(x.file, "components/button.json");
}

#[test]
fn state_overrides_are_checked_after_applying() {
    let d = diags(|p| {
        p.screens.get_mut("login").unwrap().states.insert(
            "big".into(),
            State {
                status_bar: None,
                overrides: vec![Override {
                    op: OverrideOp::Set,
                    index: None,
                    node: None,
                    target: "submit".into(),
                    set: BTreeMap::from([("variant.kind".to_string(), json!("huge"))]),
                }],
            },
        );
    });
    let x = find(&d, DiagCode::UnknownVariantValue);
    assert_eq!(x.file, "screens/login.json");
    assert_eq!(x.at.as_deref(), Some("states.big.overrides[0]"));

    let d = diags(|p| {
        p.screens
            .get_mut("login")
            .unwrap()
            .states
            .get_mut("error")
            .unwrap()
            .overrides[0]
            .set
            .insert("props.nope".into(), json!("x"));
    });
    assert!(has(&d, DiagCode::UnknownProp));

    let d = diags(|p| {
        p.screens
            .get_mut("login")
            .unwrap()
            .states
            .get_mut("error")
            .unwrap()
            .overrides[0]
            .set
            .insert("fill".into(), json!("{color.nope}"));
    });
    assert!(has(&d, DiagCode::UnknownToken));
}

#[test]
fn base_problems_are_not_repeated_per_state() {
    let d = diags(|p| {
        p.screens
            .get_mut("login")
            .unwrap()
            .root
            .find_mut("title")
            .unwrap()
            .fill = Some(color("{color.nope}"))
    });
    assert_eq!(
        d.iter()
            .filter(|x| x.code == DiagCode::UnknownToken)
            .count(),
        1
    );
}

#[test]
fn invalid_override_reports_location() {
    let d = diags(|p| {
        p.screens
            .get_mut("login")
            .unwrap()
            .states
            .get_mut("error")
            .unwrap()
            .overrides[0]
            .set
            .insert("bogus".into(), json!(1));
    });
    let x = find(&d, DiagCode::InvalidOverride);
    assert_eq!(x.at.as_deref(), Some("states.error.overrides[0]"));
}

#[test]
fn diagnostics_are_sorted_and_serialize_screaming_snake() {
    let d = diags(|p| {
        p.manifest.schema = "x".into();
        p.flows.start = Some("nowhere".into());
        p.screens.get_mut("login").unwrap().device = Some("nokia".into());
    });
    let keys: Vec<(&str, Option<&str>)> = d
        .iter()
        .map(|x| (x.file.as_str(), x.at.as_deref()))
        .collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(keys, sorted);
    let v = serde_json::to_value(find(&d, DiagCode::UnknownDevice)).unwrap();
    assert_eq!(v["code"], "UNKNOWN_DEVICE");
    assert_eq!(v["severity"], "error");
}

#[test]
fn state_finding_is_attributed_to_the_first_override_only() {
    let d = diags(|p| {
        p.screens.get_mut("login").unwrap().states.insert(
            "big".into(),
            State {
                status_bar: None,
                overrides: vec![
                    Override {
                        op: OverrideOp::Set,
                        index: None,
                        node: None,
                        target: "submit".into(),
                        set: BTreeMap::from([("variant.kind".to_string(), json!("huge"))]),
                    },
                    Override {
                        op: OverrideOp::Set,
                        index: None,
                        node: None,
                        target: "title".into(),
                        set: BTreeMap::from([("text".to_string(), json!("Hi"))]),
                    },
                    Override {
                        op: OverrideOp::Set,
                        index: None,
                        node: None,
                        target: "email".into(),
                        set: BTreeMap::from([("props.label".to_string(), json!("Mail"))]),
                    },
                ],
            },
        );
    });
    let hits: Vec<&Diagnostic> = d
        .iter()
        .filter(|x| x.code == DiagCode::UnknownVariantValue)
        .collect();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].at.as_deref(), Some("states.big.overrides[0]"));
}

#[test]
fn src_prop_bindings_in_components_are_checked_as_props() {
    let d = diags(|p| {
        p.components
            .get_mut("button")
            .unwrap()
            .base
            .find_mut("label")
            .unwrap()
            .src = Some("{props.icon}".into())
    });
    assert!(d.is_empty(), "{d:?}");
    let d = diags(|p| {
        p.components
            .get_mut("button")
            .unwrap()
            .base
            .find_mut("label")
            .unwrap()
            .src = Some("{props.nope}".into())
    });
    let x = find(&d, DiagCode::UnknownProp);
    assert_eq!(x.at.as_deref(), Some("label.src"));
    assert!(!has(&d, DiagCode::UnknownAsset));
}

#[test]
fn set_state_links_and_annotations_must_point_at_existing_targets() {
    let link = |state: &str| -> protodactyl_model::FlowLink {
        serde_json::from_value(json!({
            "from": "login/submit",
            "on": "long-press",
            "action": "set-state",
            "state": state
        }))
        .unwrap()
    };
    let d = diags(|p| p.flows.links.push(link("ghost")));
    let x = find(&d, DiagCode::UnknownFlowTarget);
    assert_eq!(x.file, "flows.json");
    assert_eq!(x.at.as_deref(), Some("links[1]"));
    assert!(diags(|p| p.flows.links.push(link("loading"))).is_empty());

    let d = diags(|p| {
        p.screens
            .get_mut("login")
            .unwrap()
            .annotations
            .push(protodactyl_model::Annotation {
                target: "ghost".into(),
                text: "x".into(),
            })
    });
    let x = find(&d, DiagCode::UnknownAnnotationTarget);
    assert_eq!(x.file, "screens/login.json");
    assert_eq!(x.at.as_deref(), Some("annotations[1]"));
    assert_eq!(
        serde_json::to_value(x.code).unwrap(),
        json!("UNKNOWN_ANNOTATION_TARGET")
    );
}

#[test]
fn imported_sampled_is_a_warning_that_does_not_fail() {
    let d = diags(|project| {
        let node = project
            .screens
            .get_mut("login")
            .unwrap()
            .root
            .find_mut("title")
            .unwrap();
        node.imported = Some(protodactyl_model::ImportedMark::Sampled);
    });
    let w = find(&d, DiagCode::ImportedSampled);
    assert_eq!(w.severity, Severity::Warning);
    assert_eq!(w.at.as_deref(), Some("title"));
    assert!(d.iter().all(|x| x.severity != Severity::Error), "{d:?}");
}

#[test]
fn pending_assets_satisfy_asset_checks() {
    let missing = |project: &mut Project| {
        let node = project
            .screens
            .get_mut("login")
            .unwrap()
            .root
            .find_mut("title")
            .unwrap();
        node.r#type = NodeKind::Image;
        node.src = Some("images/imported/x.png".into());
    };
    assert!(has(&diags(missing), DiagCode::UnknownAsset));
    let pending = diags(|project| {
        missing(project);
        project
            .pending_assets
            .insert("images/imported/x.png".to_string());
    });
    assert!(!has(&pending, DiagCode::UnknownAsset), "{pending:?}");
}

#[test]
fn tokens_rename_moves_meta_and_drops_empty_group() {
    let dir = copy_fixture("basic");
    let mut p = Project::load(dir.path()).unwrap();
    p.tokens.rename("radius.md", "shape.round").unwrap();
    assert!(p.tokens.get("radius.md").is_none());
    assert!(p.tokens.get("shape.round").is_some());
    let json = p.tokens.to_json();
    assert!(json.get("radius").is_none());
    assert!(json["shape"]["round"].is_object());
    assert!(p.tokens.rename("nope", "x.y").is_err());
    assert!(p.tokens.rename("space.sm", "space.md").is_err());
    assert!(p.tokens.get("space.sm").is_some());
}

fn scroll_y() -> protodactyl_model::Scroll {
    protodactyl_model::Scroll {
        axis: protodactyl_model::ScrollAxis::Y,
        x: 0.0,
        y: 0.0,
    }
}

#[test]
fn scroll_on_text_is_invalid_value() {
    let d = diags(|p| {
        let title = p
            .screens
            .get_mut("login")
            .unwrap()
            .root
            .find_mut("title")
            .unwrap();
        title.scroll = Some(scroll_y());
    });
    let found = find(&d, DiagCode::InvalidValue);
    assert_eq!(found.severity, Severity::Error);
    assert_eq!(found.at.as_deref(), Some("title.scroll"));
    assert!(found.message.contains("scroll"), "{}", found.message);
    assert!(found.message.contains("text"), "{}", found.message);
    assert!(
        found.hint.as_deref().unwrap_or("").contains("frame"),
        "{:?}",
        found.hint
    );
    let d = diags(|p| {
        let title = p
            .screens
            .get_mut("login")
            .unwrap()
            .root
            .find_mut("title")
            .unwrap();
        title.safe_area = vec![protodactyl_model::Edge::Top];
    });
    let found = find(&d, DiagCode::InvalidValue);
    assert!(found.message.contains("safeArea"), "{}", found.message);
    assert_eq!(
        serde_json::to_value(found.code).unwrap(),
        json!("INVALID_VALUE")
    );
}

#[test]
fn scroll_hug_warns() {
    let d = diags(|p| {
        let screen = p.screens.get_mut("login").unwrap();
        screen.root.scroll = Some(scroll_y());
        screen.root.size = Some(protodactyl_model::Size {
            h: Some(protodactyl_model::SizeValue::Hug),
            ..Default::default()
        });
    });
    let found = find(&d, DiagCode::ScrollHug);
    assert_eq!(found.severity, Severity::Warning);
    assert_eq!(found.at.as_deref(), Some("root"));
    assert!(found.message.contains("hug"), "{}", found.message);
    assert!(found.message.contains("h"), "{}", found.message);
    assert!(
        found.hint.as_deref().unwrap_or("").contains("fill"),
        "{:?}",
        found.hint
    );
    let d = diags(|p| {
        let screen = p.screens.get_mut("login").unwrap();
        screen.root.scroll = Some(scroll_y());
        screen.root.size = Some(protodactyl_model::Size {
            w: Some(protodactyl_model::SizeValue::Hug),
            ..Default::default()
        });
    });
    assert!(!has(&d, DiagCode::ScrollHug), "{d:?}");
}

#[test]
fn safe_area_on_none_frame_warns() {
    let d = diags(|p| {
        let root = &mut p.screens.get_mut("login").unwrap().root;
        root.safe_area = vec![protodactyl_model::Edge::Top];
        root.layout.as_mut().unwrap().mode = protodactyl_model::LayoutMode::None;
    });
    let found = find(&d, DiagCode::SafeAreaIgnored);
    assert_eq!(found.severity, Severity::Warning);
    assert_eq!(found.at.as_deref(), Some("root"));
    assert!(found.message.contains("none"), "{}", found.message);
    assert!(
        found.hint.as_deref().unwrap_or("").contains("column"),
        "{:?}",
        found.hint
    );
    let d = diags(|p| {
        let root = &mut p.screens.get_mut("login").unwrap().root;
        root.safe_area = vec![protodactyl_model::Edge::Top];
        root.layout = None;
    });
    assert!(has(&d, DiagCode::SafeAreaIgnored));
    let d = diags(|p| {
        p.screens.get_mut("login").unwrap().root.safe_area = vec![protodactyl_model::Edge::Top];
    });
    assert!(!has(&d, DiagCode::SafeAreaIgnored), "{d:?}");
}

fn state_setting(target: &str, key: &str, value: serde_json::Value) -> State {
    State {
        status_bar: None,
        overrides: vec![Override {
            op: OverrideOp::Set,
            index: None,
            node: None,
            target: target.into(),
            set: BTreeMap::from([(key.to_string(), value)]),
        }],
    }
}

#[test]
fn negative_scroll_offset_is_invalid_value() {
    let d = diags(|p| {
        p.screens.get_mut("login").unwrap().root.scroll = Some(protodactyl_model::Scroll {
            axis: protodactyl_model::ScrollAxis::Y,
            x: 0.0,
            y: -5.0,
        });
    });
    let found = find(&d, DiagCode::InvalidValue);
    assert_eq!(found.severity, Severity::Error);
    assert_eq!(found.at.as_deref(), Some("root.scroll.y"));
    assert!(found.message.contains("\"root\""), "{}", found.message);
    assert!(found.message.contains("-5"), "{}", found.message);
    assert!(found.message.contains("0 or more"), "{}", found.message);
    let d = diags(|p| {
        p.screens.get_mut("login").unwrap().root.scroll = Some(protodactyl_model::Scroll {
            axis: protodactyl_model::ScrollAxis::X,
            x: -1.0,
            y: 0.0,
        });
    });
    assert_eq!(
        find(&d, DiagCode::InvalidValue).at.as_deref(),
        Some("root.scroll.x")
    );
    let d = diags(|p| {
        let screen = p.screens.get_mut("login").unwrap();
        screen.root.scroll = Some(scroll_y());
        screen
            .states
            .insert("up".into(), state_setting("root", "scroll.y", json!(-20)));
    });
    let found = find(&d, DiagCode::InvalidValue);
    assert!(found.message.contains("-20"), "{}", found.message);
    let d = diags(|p| {
        p.screens.get_mut("login").unwrap().root.scroll = Some(protodactyl_model::Scroll {
            axis: protodactyl_model::ScrollAxis::Y,
            x: 0.0,
            y: 5000.0,
        });
    });
    assert!(!has(&d, DiagCode::InvalidValue), "{d:?}");
}

#[test]
fn duplicate_safe_area_edges_are_invalid_value() {
    let d = diags(|p| {
        p.screens.get_mut("login").unwrap().root.safe_area =
            vec![protodactyl_model::Edge::Top, protodactyl_model::Edge::Top];
    });
    let found = find(&d, DiagCode::InvalidValue);
    assert_eq!(found.at.as_deref(), Some("root.safeArea"));
    assert!(found.message.contains("top"), "{}", found.message);
    let d = diags(|p| {
        p.screens.get_mut("login").unwrap().root.safe_area = vec![
            protodactyl_model::Edge::Top,
            protodactyl_model::Edge::Bottom,
        ];
    });
    assert!(!has(&d, DiagCode::InvalidValue), "{d:?}");
}

#[test]
fn scroll_override_without_scroll_names_node_and_says_what_to_do() {
    let d = diags(|p| {
        p.screens
            .get_mut("login")
            .unwrap()
            .states
            .insert("down".into(), state_setting("root", "scroll.y", json!(50)));
    });
    let found = find(&d, DiagCode::InvalidOverride);
    assert!(found.message.contains("\"root\""), "{}", found.message);
    assert!(found.message.contains("login"), "{}", found.message);
    assert!(found.message.contains("down"), "{}", found.message);
    let hint = found.hint.as_deref().unwrap_or("");
    assert!(hint.contains("\"scroll\": {\"axis\": \"y\"}"), "{hint}");
    assert!(hint.contains("whole"), "{hint}");
}

#[test]
fn scroll_hug_default_size_warns_for_non_root_frames_only() {
    let d = diags(|p| {
        let root = &mut p.screens.get_mut("login").unwrap().root;
        root.scroll = Some(scroll_y());
        root.size = None;
    });
    assert!(!has(&d, DiagCode::ScrollHug), "{d:?}");
    let d = diags(|p| {
        let root = &mut p.screens.get_mut("login").unwrap().root;
        let child: protodactyl_model::Node = serde_json::from_value(json!({
            "id": "list", "type": "frame", "scroll": {"axis": "y"}
        }))
        .unwrap();
        root.children.push(child);
    });
    let found = find(&d, DiagCode::ScrollHug);
    assert_eq!(found.at.as_deref(), Some("list"));
    assert!(found.message.contains("hug"), "{}", found.message);
}

fn icon_diags(kind: NodeKind, src: &str) -> Vec<Diagnostic> {
    diags(|project| {
        let node = project
            .screens
            .get_mut("login")
            .unwrap()
            .root
            .find_mut("title")
            .unwrap();
        node.r#type = kind;
        node.src = Some(src.into());
    })
}

#[test]
fn bundled_icon_names_validate_on_icon_nodes() {
    for src in ["search", "lucide:search", "home", "shopping-cart"] {
        let d = icon_diags(NodeKind::Icon, src);
        assert!(d.is_empty(), "{src}: {d:?}");
    }
}

#[test]
fn unknown_icon_is_error_with_closest_hint() {
    let d = icon_diags(NodeKind::Icon, "serch");
    let diagnostic = find(&d, DiagCode::UnknownIcon);
    assert_eq!(diagnostic.severity, Severity::Error);
    assert_eq!(diagnostic.at.as_deref(), Some("title.src"));
    let hint = diagnostic.hint.as_deref().unwrap();
    assert!(hint.contains("\"search\""), "{hint}");
    assert!(hint.contains("protodactyl icon search"), "{hint}");
}

#[test]
fn unknown_icon_without_close_name_still_points_at_search() {
    let d = icon_diags(NodeKind::Icon, "qqqqqqqqqqqq");
    let hint = find(&d, DiagCode::UnknownIcon).hint.clone().unwrap();
    assert!(hint.contains("protodactyl icon search"), "{hint}");
    assert!(!hint.contains("did you mean"), "{hint}");
}

#[test]
fn icon_name_mistakes_get_actionable_messages() {
    let capital = icon_diags(NodeKind::Icon, "Search");
    let hint = find(&capital, DiagCode::UnknownIcon).hint.clone().unwrap();
    assert!(hint.contains("\"search\""), "{hint}");
    let message = find(&capital, DiagCode::UnknownIcon).message.clone();
    assert!(message.contains("lowercase"), "{message}");

    let empty = icon_diags(NodeKind::Icon, "lucide:");
    let diagnostic = find(&empty, DiagCode::UnknownIcon);
    assert!(diagnostic.message.contains("no name"), "{diagnostic:?}");
    assert!(
        diagnostic
            .hint
            .as_deref()
            .unwrap()
            .contains("protodactyl icon search"),
        "{diagnostic:?}"
    );

    let other = icon_diags(NodeKind::Icon, "material:search");
    let diagnostic = find(&other, DiagCode::UnknownIcon);
    assert!(diagnostic.message.contains("lucide"), "{diagnostic:?}");
    assert!(
        diagnostic.hint.as_deref().unwrap().contains("\"search\""),
        "{diagnostic:?}"
    );

    let synonym = icon_diags(NodeKind::Icon, "close");
    let hint = find(&synonym, DiagCode::UnknownIcon).hint.clone().unwrap();
    assert!(hint.contains("did you mean \"x\"?"), "{hint}");
}

#[test]
fn icon_name_on_image_is_invalid() {
    let d = icon_diags(NodeKind::Image, "search");
    let diagnostic = find(&d, DiagCode::InvalidValue);
    assert_eq!(diagnostic.at.as_deref(), Some("title.src"));
    assert_eq!(
        diagnostic.hint.as_deref(),
        Some("image src is an asset path or placeholder:<seed>")
    );
    assert!(!has(&d, DiagCode::UnknownAsset));
    assert!(!has(&d, DiagCode::UnknownIcon));
}

#[test]
fn image_asset_path_is_still_an_asset_check() {
    let d = icon_diags(NodeKind::Image, "images/none.png");
    assert!(has(&d, DiagCode::UnknownAsset));
    assert!(!has(&d, DiagCode::InvalidValue));
}

#[test]
fn missing_asset_path_on_icon_node_is_still_unknown_asset() {
    for src in ["icons/none.svg", "none.svg"] {
        let d = icon_diags(NodeKind::Icon, src);
        assert!(has(&d, DiagCode::UnknownAsset), "{src}: {d:?}");
        assert!(!has(&d, DiagCode::UnknownIcon), "{src}: {d:?}");
    }
}

#[test]
fn asset_icon_still_validates() {
    let dir = copy_fixture("basic");
    let assets = dir.path().join("design/assets/icons");
    std::fs::create_dir_all(&assets).unwrap();
    std::fs::write(
        assets.join("x.svg"),
        "<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
    )
    .unwrap();
    let mut project = Project::load(dir.path()).unwrap();
    let node = project
        .screens
        .get_mut("login")
        .unwrap()
        .root
        .find_mut("title")
        .unwrap();
    node.r#type = NodeKind::Icon;
    node.src = Some("icons/x.svg".into());
    let d = validate(&project);
    assert!(d.is_empty(), "{d:?}");
}

#[test]
fn vector_path_data_is_not_an_icon_name() {
    let dir = copy_fixture("render");
    let project = Project::load(dir.path()).unwrap();
    let d = validate(&project);
    assert!(!has(&d, DiagCode::UnknownIcon), "{d:?}");
    assert!(!has(&d, DiagCode::InvalidValue), "{d:?}");
    let diagnostics = icon_diags(NodeKind::Vector, "serch");
    assert!(
        !diagnostics
            .iter()
            .any(|d| d.code == DiagCode::UnknownIcon || d.code == DiagCode::UnknownAsset),
        "{diagnostics:?}"
    );
    assert!(has(&diagnostics, DiagCode::InvalidValue), "{diagnostics:?}");
}

#[test]
fn icon_prop_values_are_checked_as_icon_names() {
    let bad = diags(|project| {
        let node = project
            .screens
            .get_mut("login")
            .unwrap()
            .root
            .find_mut("title")
            .unwrap();
        node.r#type = NodeKind::Instance;
        node.component = Some("button".into());
        node.props.insert("icon".into(), json!("serch"));
    });
    let diagnostic = find(&bad, DiagCode::UnknownIcon);
    assert_eq!(diagnostic.at.as_deref(), Some("title.props.icon"));
    assert!(diagnostic.hint.as_deref().unwrap().contains("\"search\""));
    let good = diags(|project| {
        let node = project
            .screens
            .get_mut("login")
            .unwrap()
            .root
            .find_mut("title")
            .unwrap();
        node.r#type = NodeKind::Instance;
        node.component = Some("button".into());
        node.props.insert("icon".into(), json!("lucide:search"));
    });
    assert!(!has(&good, DiagCode::UnknownIcon), "{good:?}");
}

#[test]
fn unknown_icon_code_serializes() {
    assert_eq!(
        serde_json::to_value(DiagCode::UnknownIcon).unwrap(),
        json!("UNKNOWN_ICON")
    );
}

#[test]
fn classify_src_follows_the_node_kind() {
    use protodactyl_model::assets::{SrcKind, classify_icon_prop, classify_src};
    assert_eq!(classify_src(NodeKind::Icon, "search"), SrcKind::Icon);
    assert_eq!(classify_src(NodeKind::Icon, "lucide:search"), SrcKind::Icon);
    assert_eq!(classify_src(NodeKind::Icon, "icons/a.svg"), SrcKind::Asset);
    assert_eq!(classify_src(NodeKind::Icon, "a.svg"), SrcKind::Asset);
    assert_eq!(classify_src(NodeKind::Image, "search"), SrcKind::Asset);
    assert_eq!(
        classify_src(NodeKind::Vector, "M 0 0 L 1 1"),
        SrcKind::Asset
    );
    assert_eq!(classify_icon_prop("search"), SrcKind::Icon);
    assert_eq!(classify_icon_prop("icons/a.svg"), SrcKind::Asset);
}

fn title_diags(patch: impl FnOnce(&mut protodactyl_model::Node)) -> Vec<Diagnostic> {
    diags(|project| {
        let node = project
            .screens
            .get_mut("login")
            .unwrap()
            .root
            .find_mut("title")
            .unwrap();
        patch(node);
    })
}

fn invalid(d: &[Diagnostic]) -> &Diagnostic {
    let found = find(d, DiagCode::InvalidValue);
    assert_eq!(found.severity, Severity::Error);
    found
}

#[test]
fn placeholder_src_on_image_validates() {
    let d = icon_diags(NodeKind::Image, "placeholder:smash-burger");
    assert!(d.is_empty(), "{d:?}");
}

#[test]
fn placeholder_src_without_seed_is_invalid_value() {
    let d = icon_diags(NodeKind::Image, "placeholder:");
    let found = invalid(&d);
    assert_eq!(found.at.as_deref(), Some("title.src"));
    assert!(found.message.contains("empty"), "{}", found.message);
    assert!(found.hint.as_deref().unwrap().contains("smash-burger"));
}

#[test]
fn placeholder_seed_over_64_characters_is_invalid_value() {
    let long = format!("placeholder:{}", "a".repeat(70));
    let d = icon_diags(NodeKind::Image, &long);
    let found = invalid(&d);
    assert!(found.message.contains("70"), "{}", found.message);
    assert!(found.message.contains("64"), "{}", found.message);
    let exact = format!("placeholder:{}", "a".repeat(64));
    assert!(icon_diags(NodeKind::Image, &exact).is_empty());
}

#[test]
fn placeholder_src_on_icon_node_is_invalid_value() {
    let d = icon_diags(NodeKind::Icon, "placeholder:burger");
    let found = invalid(&d);
    assert!(!has(&d, DiagCode::UnknownIcon));
    assert!(found.hint.as_deref().unwrap().contains("bundled icon name"));
    assert!(found.hint.as_deref().unwrap().contains("asset path"));
}

#[test]
fn placeholder_fill_seed_is_checked() {
    let d = title_diags(|n| {
        n.fill =
            Some(serde_json::from_value(json!({ "type": "placeholder", "seed": "" })).unwrap());
    });
    assert_eq!(invalid(&d).at.as_deref(), Some("title.fill.seed"));
    let d = title_diags(|n| {
        n.fill = Some(
            serde_json::from_value(json!({ "type": "placeholder", "seed": "burger" })).unwrap(),
        );
    });
    assert!(d.is_empty(), "{d:?}");
    let d = title_diags(|n| {
        n.fill = Some(
            serde_json::from_value(json!({ "type": "image", "src": "placeholder:burger" }))
                .unwrap(),
        );
    });
    assert!(d.is_empty(), "{d:?}");
}

#[test]
fn fit_on_a_frame_is_invalid_value() {
    let d = title_diags(|n| {
        n.r#type = NodeKind::Frame;
        n.fit = Some(protodactyl_model::ImageFit::Cover);
    });
    let found = invalid(&d);
    assert_eq!(found.at.as_deref(), Some("title.fit"));
    assert!(found.message.contains("only an image"), "{}", found.message);
    let d = title_diags(|n| {
        n.r#type = NodeKind::Image;
        n.src = Some("placeholder:x".into());
        n.fit = Some(protodactyl_model::ImageFit::Contain);
    });
    assert!(d.is_empty(), "{d:?}");
}

#[test]
fn text_decoration_on_a_frame_is_invalid_value() {
    let d = title_diags(|n| {
        n.r#type = NodeKind::Frame;
        n.text_decoration = Some(protodactyl_model::TextDecoration::Underline);
    });
    let found = invalid(&d);
    assert_eq!(found.at.as_deref(), Some("title.textDecoration"));
    assert!(found.message.contains("only a text"), "{}", found.message);
    let d =
        title_diags(|n| n.text_decoration = Some(protodactyl_model::TextDecoration::LineThrough));
    assert!(d.is_empty(), "{d:?}");
}

#[test]
fn unknown_decoration_and_style_name_the_choices() {
    let error = serde_json::from_value::<protodactyl_model::Node>(
        json!({ "id": "a", "type": "text", "textDecoration": "strikethrough" }),
    )
    .unwrap_err()
    .to_string();
    assert!(
        error.contains("underline") && error.contains("line-through"),
        "{error}"
    );
    let error = serde_json::from_value::<protodactyl_model::Paint>(
        json!({ "type": "placeholder", "seed": "a", "style": "round" }),
    )
    .unwrap_err()
    .to_string();
    assert!(
        error.contains("photo") && error.contains("avatar"),
        "{error}"
    );
    let error =
        serde_json::from_value::<protodactyl_model::Paint>(json!({ "type": "placeholder" }))
            .unwrap_err()
            .to_string();
    assert!(error.contains("seed"), "{error}");
}

#[test]
fn placeholder_paint_round_trips() {
    let value =
        json!({ "type": "placeholder", "seed": "pizza", "label": "Pizza", "style": "avatar" });
    let paint: protodactyl_model::Paint = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(serde_json::to_value(&paint).unwrap(), value);
    let plain: protodactyl_model::Paint =
        serde_json::from_value(json!({ "type": "placeholder", "seed": "pizza" })).unwrap();
    assert_eq!(
        serde_json::to_value(&plain).unwrap(),
        json!({ "type": "placeholder", "seed": "pizza", "style": "photo" })
    );
}

fn with_state(p: &mut Project, screen: &str, name: &str, overrides: serde_json::Value) {
    let state: State = serde_json::from_value(json!({ "overrides": overrides })).unwrap();
    p.screens
        .get_mut(screen)
        .unwrap()
        .states
        .insert(name.to_string(), state);
}

fn state_diags(overrides: serde_json::Value) -> Vec<Diagnostic> {
    diags(|p| with_state(p, "login", "promo", overrides))
}

fn invalid_override_messages(d: &[Diagnostic]) -> Vec<String> {
    d.iter()
        .filter(|x| x.code == DiagCode::InvalidOverride)
        .map(|x| x.message.clone())
        .collect()
}

#[test]
fn structural_override_that_is_valid_adds_no_diagnostics() {
    let d = state_diags(json!([
        {"op": "add", "target": "root", "index": 1, "node": {"id": "banner", "type": "rect", "size": {"w": "fill", "h": 40}}},
        {"op": "remove", "target": "spacer"},
        {"op": "replace", "target": "title", "node": {"id": "title-2", "type": "text", "text": "Hi"}}
    ]));
    assert!(d.is_empty(), "{d:?}");
}

#[test]
fn add_without_node_is_invalid_override() {
    let d = state_diags(json!([{"op": "add", "target": "root"}]));
    let x = find(&d, DiagCode::InvalidOverride);
    assert_eq!(x.at.as_deref(), Some("states.promo.overrides[0]"));
    assert!(x.message.contains("add needs \"node\""), "{}", x.message);
    assert!(x.hint.is_some());
}

#[test]
fn add_duplicate_id_is_invalid_override() {
    let d = state_diags(json!([
        {"op": "add", "target": "root", "node": {"id": "email", "type": "rect"}}
    ]));
    let x = find(&d, DiagCode::InvalidOverride);
    assert!(
        x.message
            .contains("\"email\" already exists in state promo"),
        "{}",
        x.message
    );
    assert!(x.message.contains("login"));
}

#[test]
fn set_after_remove_is_invalid_override() {
    let d = state_diags(json!([
        {"op": "remove", "target": "email"},
        {"target": "email", "set": {"props.label": "Mail"}}
    ]));
    let x = find(&d, DiagCode::InvalidOverride);
    assert_eq!(x.at.as_deref(), Some("states.promo.overrides[1]"));
    assert!(
        x.message
            .contains("target \"email\" was removed by an earlier override"),
        "{}",
        x.message
    );
}

#[test]
fn replace_without_node_and_index_on_non_add_are_invalid() {
    let d = state_diags(json!([
        {"op": "replace", "target": "title"},
        {"op": "remove", "target": "title", "index": 0},
        {"target": "title", "set": {}}
    ]));
    let messages = invalid_override_messages(&d);
    assert_eq!(messages.len(), 3, "{messages:?}");
    assert!(messages[0].contains("replace needs \"node\""));
    assert!(messages[1].contains("\"index\" is only for add"));
    assert!(messages[2].contains("set needs at least one property"));
}

#[test]
fn replaced_id_cannot_be_targeted_later() {
    let d = state_diags(json!([
        {"op": "replace", "target": "title", "node": {"id": "headline", "type": "text"}},
        {"target": "title", "set": {"text": "x"}}
    ]));
    let x = find(&d, DiagCode::InvalidOverride);
    assert!(
        x.message
            .contains("target \"title\" was replaced by \"headline\" in an earlier override")
    );
}

#[test]
fn override_inside_a_component_instance_is_invalid_override() {
    let d = state_diags(json!([{"op": "remove", "target": "label"}]));
    let x = find(&d, DiagCode::InvalidOverride);
    assert!(
        x.message
            .contains("instance children are changed through props and variants")
    );
    assert!(!has(&d, DiagCode::UnknownStateTarget));
}

#[test]
fn unknown_structural_target_is_unknown_state_target_with_a_hint() {
    let d = state_diags(json!([{"op": "remove", "target": "emial"}]));
    let x = find(&d, DiagCode::UnknownStateTarget);
    assert!(x.hint.as_deref().unwrap().contains("\"email\""));
}

#[test]
fn flow_from_state_added_node_validates() {
    let link = || -> protodactyl_model::FlowLink {
        serde_json::from_value(json!({
            "from": "login/banner", "on": "tap", "action": "navigate", "to": "home"
        }))
        .unwrap()
    };
    let d = diags(|p| {
        with_state(
            p,
            "login",
            "promo",
            json!([{"op": "add", "target": "root", "node": {"id": "banner", "type": "rect"}}]),
        );
        p.flows.links.push(link());
    });
    assert!(!has(&d, DiagCode::UnknownFlowSource), "{d:?}");
    let d = diags(|p| p.flows.links.push(link()));
    assert!(has(&d, DiagCode::UnknownFlowSource));
}

#[test]
fn annotation_on_a_node_a_state_removes_stays_valid() {
    let d = state_diags(json!([{"op": "remove", "target": "submit"}]));
    assert!(d.is_empty(), "{d:?}");
}

#[test]
fn added_nodes_are_validated_like_base_nodes() {
    let d = state_diags(json!([
        {"op": "add", "target": "root", "node": {"id": "chip", "type": "icon", "src": "icon:no-such-icon-anywhere"}}
    ]));
    let x = d
        .iter()
        .find(|x| x.code == DiagCode::UnknownIcon)
        .unwrap_or_else(|| panic!("{d:?}"));
    assert_eq!(x.at.as_deref(), Some("states.promo.overrides[0]"));
    assert!(x.message.contains("chip"), "{}", x.message);

    let d = state_diags(json!([
        {"op": "add", "target": "root", "node": {"id": "tile", "type": "rect", "fill": "{color.nope}"}}
    ]));
    let x = find(&d, DiagCode::UnknownToken);
    assert_eq!(x.at.as_deref(), Some("states.promo.overrides[0]"));

    let d = state_diags(json!([
        {"op": "add", "target": "root", "node": {"id": "tile", "type": "instance", "component": "ghost"}}
    ]));
    assert!(has(&d, DiagCode::UnknownComponent));

    let d = state_diags(json!([
        {"op": "add", "target": "root", "node": {"id": "tile", "type": "text", "scroll": {"axis": "y"}}}
    ]));
    assert!(
        d.iter()
            .any(|x| x.message.contains("only a frame can have \"scroll\"")),
        "{d:?}"
    );
}

#[test]
fn an_id_set_in_a_state_is_reported_and_an_equal_one_is_not() {
    let d = state_diags(json!([
        {"target": "title", "set": {"opacity": 0.5}},
        {"target": "title", "set": {"id": "headline"}}
    ]));
    let x = find(&d, DiagCode::InvalidOverride);
    assert_eq!(x.severity, Severity::Error);
    assert_eq!(x.at.as_deref(), Some("states.promo.overrides[1]"));
    assert_eq!(x.message, "a state cannot change the id of \"title\"");
    assert!(
        x.hint.as_deref().unwrap().contains("base screen"),
        "{:?}",
        x.hint
    );

    let d = state_diags(json!([{"target": "root", "set": {"children.0.id": "headline"}}]));
    assert!(has(&d, DiagCode::InvalidOverride), "{d:?}");

    let d = state_diags(json!([{"target": "title", "set": {"id": "title"}}]));
    assert!(!has(&d, DiagCode::InvalidOverride), "{d:?}");
}

#[test]
fn set_override_keeps_validating_after_a_state_adds_nodes() {
    let d = state_diags(json!([
        {"op": "add", "target": "root", "node": {"id": "banner", "type": "rect"}},
        {"target": "banner", "set": {"bogus": 1}}
    ]));
    let x = find(&d, DiagCode::InvalidOverride);
    assert_eq!(x.at.as_deref(), Some("states.promo.overrides[1]"));
}
