use std::str::FromStr;

use protodactyl_context::{
    ExportTarget, export_name, export_name_with_modes, export_tokens, first_mode_only_tokens,
    name_collisions,
};
use protodactyl_model::{Target, Token, TokenType, TokenValue, Tokens};
use serde_json::{Value, json};

fn load_basic() -> Tokens {
    let value: Value =
        serde_json::from_str(include_str!("../../../fixtures/basic/design/tokens.json")).unwrap();
    Tokens::from_json(&value).unwrap()
}

fn expected(file: &str) -> &'static str {
    match file {
        "protodactyl_tokens.dart" => include_str!("expected/basic/protodactyl_tokens.dart"),
        "ProtodactylTokens.kt" => include_str!("expected/basic/ProtodactylTokens.kt"),
        "tokens.ts" => include_str!("expected/basic/tokens.ts"),
        "tokens.css" => include_str!("expected/basic/tokens.css"),
        _ => panic!("unknown expected file {file}"),
    }
}

fn tokens_with(paths: &[&str]) -> Tokens {
    let mut tokens = Tokens::default();
    tokens.modes = vec!["light".to_string()];
    for path in paths {
        let kind = if path.starts_with("color.") {
            TokenType::Color
        } else {
            TokenType::Dimension
        };
        let value = if kind == TokenType::Color {
            json!("#2563EB")
        } else {
            json!(16)
        };
        tokens
            .set(
                path,
                Token {
                    kind,
                    value: TokenValue::Single(value),
                },
            )
            .unwrap();
    }
    tokens
}

fn tokens_with_entries(entries: &[(&str, TokenType, Value)]) -> Tokens {
    let mut tokens = Tokens::default();
    tokens.modes = vec!["light".to_string()];
    for (path, kind, value) in entries {
        tokens
            .set(
                path,
                Token {
                    kind: *kind,
                    value: TokenValue::Single(value.clone()),
                },
            )
            .unwrap();
    }
    tokens
}

fn assert_name_emitted(target: ExportTarget, path: &str, kind: TokenType, output: &str) {
    let name = export_name(target, path, kind);
    match target {
        ExportTarget::Web if name.starts_with("var(--") => {
            let property = name
                .strip_prefix("var(--")
                .unwrap()
                .strip_suffix(')')
                .unwrap();
            assert!(
                output.contains(&format!("--{property}:")),
                "{name}\n{output}"
            );
        }
        ExportTarget::Web => assert!(output.contains(&name), "{name}\n{output}"),
        _ => {
            let (holder, member) = name.split_once('.').unwrap();
            assert!(output.contains(holder), "{name}\n{output}");
            assert!(output.contains(member), "{name}\n{output}");
        }
    }
}

fn single_mode_tokens() -> Tokens {
    tokens_with(&["color.primary", "space.md"])
}

#[test]
fn basic_exports_match_golden() {
    let tokens = load_basic();
    for (target, file) in [
        (ExportTarget::Flutter, "protodactyl_tokens.dart"),
        (ExportTarget::Compose, "ProtodactylTokens.kt"),
        (ExportTarget::Rn, "tokens.ts"),
        (ExportTarget::Web, "tokens.css"),
    ] {
        assert_eq!(
            export_tokens(target, &tokens).unwrap(),
            expected(file),
            "{file}"
        );
    }
}

#[test]
fn names_match_table() {
    assert_eq!(
        export_name(ExportTarget::Flutter, "color.on-surface", TokenType::Color),
        "AppColors.onSurface"
    );
    assert_eq!(
        export_name(ExportTarget::Rn, "space.md", TokenType::Dimension),
        "spacing.md"
    );
    assert_eq!(
        export_name(ExportTarget::Web, "color.primary", TokenType::Color),
        "var(--color-primary)"
    );
    assert_eq!(
        export_name(ExportTarget::Compose, "size.card", TokenType::Dimension),
        "AppDimens.sizeCard"
    );
}

#[test]
fn identifiers_are_valid_in_every_target() {
    let tokens = tokens_with(&[
        "color.on-surface",
        "space.2xl",
        "color.brand.primary",
        "space.class",
    ]);
    for target in [
        ExportTarget::Flutter,
        ExportTarget::Compose,
        ExportTarget::Rn,
    ] {
        let output = export_tokens(target, &tokens).unwrap();
        assert!(output.contains("v2xl"));
        assert!(output.contains("brandPrimary"));
        assert!(!output.contains(" class ="));
        if matches!(target, ExportTarget::Flutter | ExportTarget::Compose) {
            assert!(output.contains("classToken"));
        }
    }
}

#[test]
fn single_mode_exports_flat_values() {
    let tokens = single_mode_tokens();
    assert!(
        export_tokens(ExportTarget::Rn, &tokens)
            .unwrap()
            .contains("export const colors =")
    );
    assert!(
        !export_tokens(ExportTarget::Web, &tokens)
            .unwrap()
            .contains("data-theme")
    );
}

#[test]
fn target_conversion_and_parsing_match_model() {
    for (name, target) in [
        ("flutter", Target::Flutter),
        ("compose", Target::Compose),
        ("rn", Target::Rn),
        ("web", Target::Web),
    ] {
        let export_target = ExportTarget::from_str(name).unwrap();
        assert_eq!(Target::from(export_target), target);
        assert_eq!(ExportTarget::from(target), export_target);
    }
    assert!(ExportTarget::from_str("unknown").is_err());
}

#[test]
fn aliases_resolve_per_mode() {
    let mut tokens = load_basic();
    tokens
        .set(
            "color.brand",
            Token {
                kind: TokenType::Color,
                value: TokenValue::Single(json!("{color.primary}")),
            },
        )
        .unwrap();
    let output = export_tokens(ExportTarget::Web, &tokens).unwrap();
    assert!(output.contains("--color-brand: #2563EB;"));
    assert!(output.contains("--color-brand: #60A5FA;"));
}

#[test]
fn off_group_color_uses_color_holder_in_every_target() {
    let path = "brand.primary";
    let tokens = tokens_with_entries(&[(path, TokenType::Color, json!("#2563EB"))]);
    let expected = [
        (ExportTarget::Flutter, "AppColors.brandPrimary"),
        (ExportTarget::Compose, "AppColors.brandPrimary"),
        (ExportTarget::Rn, "colors.brandPrimary"),
        (ExportTarget::Web, "var(--brand-primary)"),
    ];
    for (target, reference) in expected {
        assert_eq!(
            export_name(target, path, TokenType::Color),
            reference,
            "{target:?}"
        );
        assert_name_emitted(
            target,
            path,
            TokenType::Color,
            &export_tokens(target, &tokens).unwrap(),
        );
    }
}

#[test]
fn off_group_typography_uses_typography_holder_in_every_target() {
    let path = "heading.display";
    let tokens = tokens_with_entries(&[(
        path,
        TokenType::Typography,
        json!({
            "fontFamily": "Inter",
            "fontSize": 20,
            "fontWeight": 500,
            "lineHeight": 26
        }),
    )]);
    let expected = [
        (ExportTarget::Flutter, "AppTypography.headingDisplay"),
        (ExportTarget::Compose, "AppTypography.headingDisplay"),
        (ExportTarget::Rn, "typography.headingDisplay"),
        (ExportTarget::Web, ".type-heading-display"),
    ];
    for (target, reference) in expected {
        assert_eq!(
            export_name(target, path, TokenType::Typography),
            reference,
            "{target:?}"
        );
        assert_name_emitted(
            target,
            path,
            TokenType::Typography,
            &export_tokens(target, &tokens).unwrap(),
        );
    }
}

#[test]
fn non_layout_token_kinds_are_emitted_in_every_target() {
    let entries = [
        ("font.family", TokenType::FontFamily, json!("Inter")),
        ("font.weight", TokenType::FontWeight, json!(700)),
        ("motion.duration", TokenType::Duration, json!(200)),
    ];
    let tokens = tokens_with_entries(&entries);
    let expected_references = [
        (
            "font.family",
            TokenType::FontFamily,
            [
                "AppDimens.fontFamily",
                "AppDimens.fontFamily",
                "dimens.fontFamily",
                "var(--font-family)",
            ],
        ),
        (
            "font.weight",
            TokenType::FontWeight,
            [
                "AppDimens.fontWeight",
                "AppDimens.fontWeight",
                "dimens.fontWeight",
                "var(--font-weight)",
            ],
        ),
        (
            "motion.duration",
            TokenType::Duration,
            [
                "AppDimens.motionDuration",
                "AppDimens.motionDuration",
                "dimens.motionDuration",
                "var(--motion-duration)",
            ],
        ),
    ];
    let targets = [
        ExportTarget::Flutter,
        ExportTarget::Compose,
        ExportTarget::Rn,
        ExportTarget::Web,
    ];
    for target in targets {
        let output = export_tokens(target, &tokens).unwrap();
        for (path, kind, references) in &expected_references {
            assert_eq!(
                export_name(target, path, *kind),
                references[match target {
                    ExportTarget::Flutter => 0,
                    ExportTarget::Compose => 1,
                    ExportTarget::Rn => 2,
                    ExportTarget::Web => 3,
                }]
            );
            assert_name_emitted(target, path, *kind, &output);
        }
        match target {
            ExportTarget::Flutter => {
                assert!(output.contains("static const String fontFamily = 'Inter';"));
                assert!(output.contains("static const int fontWeight = 700;"));
                assert!(output.contains(
                    "static const Duration motionDuration = Duration(milliseconds: 200);"
                ));
            }
            ExportTarget::Compose => {
                assert!(output.contains("val fontFamily = \"Inter\""));
                assert!(output.contains("val fontWeight = 700"));
                assert!(output.contains("val motionDuration = 200"));
            }
            ExportTarget::Rn => {
                assert!(output.contains("fontFamily: 'Inter'"));
                assert!(output.contains("fontWeight: 700"));
                assert!(output.contains("motionDuration: 200"));
            }
            ExportTarget::Web => {
                assert!(output.contains("--font-family: \"Inter\";"));
                assert!(output.contains("--font-weight: 700;"));
                assert!(output.contains("--motion-duration: 200ms;"));
            }
        }
    }
}

#[test]
fn dart_typography_rounds_font_weight_to_nearest_valid_weight() {
    let tokens = tokens_with_entries(&[(
        "type.weighted",
        TokenType::Typography,
        json!({
            "fontFamily": "Inter",
            "fontSize": 16,
            "fontWeight": 450,
            "lineHeight": 24
        }),
    )]);
    let output = export_tokens(ExportTarget::Flutter, &tokens).unwrap();
    assert!(output.contains("FontWeight.w500"));
}

fn modes(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

fn light_dark(entries: &[(&str, TokenType, Value)]) -> Tokens {
    let mut tokens = tokens_with_entries(entries);
    tokens.modes = modes(&["light", "dark"]);
    tokens
}

#[test]
fn color_named_like_a_mode_is_suffixed_in_dart_and_kotlin() {
    let tokens = light_dark(&[
        ("color.dark", TokenType::Color, json!("#000000")),
        ("color.light", TokenType::Color, json!("#FFFFFF")),
        ("color.primary", TokenType::Color, json!("#2563EB")),
    ]);
    let names = modes(&["light", "dark"]);
    for target in [ExportTarget::Flutter, ExportTarget::Compose] {
        assert_eq!(
            export_name_with_modes(target, "color.dark", TokenType::Color, &names),
            "AppColors.darkToken"
        );
        assert_eq!(
            export_name_with_modes(target, "color.primary", TokenType::Color, &names),
            "AppColors.primary"
        );
        let output = export_tokens(target, &tokens).unwrap();
        assert!(output.contains("darkToken"), "{output}");
        assert!(output.contains("lightToken"), "{output}");
    }
    let flutter = export_tokens(ExportTarget::Flutter, &tokens).unwrap();
    assert!(!flutter.contains("final Color dark;"), "{flutter}");
    assert!(
        flutter.contains("static const dark = AppColors("),
        "{flutter}"
    );
    let kotlin = export_tokens(ExportTarget::Compose, &tokens).unwrap();
    assert!(kotlin.contains("val dark = AppColorScheme("), "{kotlin}");
    assert!(!kotlin.contains("val AppColors.dark:"), "{kotlin}");
    assert_eq!(
        export_name_with_modes(ExportTarget::Rn, "color.dark", TokenType::Color, &names),
        "colors.dark"
    );
    assert_eq!(
        export_name_with_modes(ExportTarget::Web, "color.dark", TokenType::Color, &names),
        "var(--color-dark)"
    );
}

#[test]
fn custom_mode_names_are_reserved_for_colors() {
    let mut tokens = light_dark(&[("color.brand", TokenType::Color, json!("#2563EB"))]);
    tokens.modes = modes(&["light", "dark", "brand"]);
    let names = modes(&["light", "dark", "brand"]);
    assert_eq!(
        export_name_with_modes(
            ExportTarget::Flutter,
            "color.brand",
            TokenType::Color,
            &names
        ),
        "AppColors.brandToken"
    );
    assert_eq!(
        export_name(ExportTarget::Flutter, "color.brand", TokenType::Color),
        "AppColors.brand"
    );
}

#[test]
fn holder_member_names_are_reserved_for_colors() {
    let reserved = [
        ("values", "values"),
        ("copy-with", "copyWith"),
        ("lerp", "lerp"),
        ("hash-code", "hashCode"),
        ("to-string", "toString"),
        ("runtime-type", "runtimeType"),
        ("no-such-method", "noSuchMethod"),
        ("type", "type"),
    ];
    for (segment, member) in reserved {
        let path = format!("color.{segment}");
        let tokens = light_dark(&[(&path, TokenType::Color, json!("#112233"))]);
        let names = modes(&["light", "dark"]);
        for target in [ExportTarget::Flutter, ExportTarget::Compose] {
            assert_eq!(
                export_name_with_modes(target, &path, TokenType::Color, &names),
                format!("AppColors.{member}Token"),
                "{target:?} {path}"
            );
            assert!(
                export_tokens(target, &tokens)
                    .unwrap()
                    .contains(&format!("{member}Token"))
            );
        }
        assert_eq!(
            export_name_with_modes(ExportTarget::Rn, &path, TokenType::Color, &names),
            format!("colors.{member}")
        );
    }
}

#[test]
fn colliding_members_fail_the_export_naming_both_paths() {
    let tokens = light_dark(&[
        ("color.brand.primary", TokenType::Color, json!("#111111")),
        ("color.brand-primary", TokenType::Color, json!("#222222")),
    ]);
    for (target, identifier) in [
        (ExportTarget::Flutter, "brandPrimary"),
        (ExportTarget::Compose, "brandPrimary"),
        (ExportTarget::Rn, "brandPrimary"),
        (ExportTarget::Web, "color-brand-primary"),
    ] {
        let error = export_tokens(target, &tokens).unwrap_err();
        assert_eq!(
            error.code,
            protodactyl_model::ErrorCode::InvalidValue,
            "{target:?}"
        );
        for needle in ["color.brand.primary", "color.brand-primary", identifier] {
            assert!(
                error.message.contains(needle),
                "{target:?}: {}",
                error.message
            );
        }
        let found = name_collisions(target, &tokens);
        assert_eq!(found.len(), 1, "{target:?}");
        assert_eq!(found[0].identifier, identifier);
    }
}

#[test]
fn digit_prefixed_member_collides_with_its_v_twin() {
    let tokens = tokens_with_entries(&[
        ("space.2xl", TokenType::Dimension, json!(48)),
        ("space.v2xl", TokenType::Dimension, json!(52)),
    ]);
    for target in [
        ExportTarget::Flutter,
        ExportTarget::Compose,
        ExportTarget::Rn,
    ] {
        let error = export_tokens(target, &tokens).unwrap_err();
        assert!(error.message.contains("space.2xl"), "{}", error.message);
        assert!(error.message.contains("space.v2xl"), "{}", error.message);
        assert!(error.message.contains("v2xl"), "{}", error.message);
    }
    assert!(export_tokens(ExportTarget::Web, &tokens).is_ok());
    assert!(name_collisions(ExportTarget::Web, &tokens).is_empty());
}

#[test]
fn tokens_in_different_holders_do_not_collide() {
    let tokens = tokens_with_entries(&[
        ("color.md", TokenType::Color, json!("#111111")),
        ("space.md", TokenType::Dimension, json!(8)),
        ("radius.md", TokenType::Dimension, json!(8)),
    ]);
    for target in [
        ExportTarget::Flutter,
        ExportTarget::Compose,
        ExportTarget::Rn,
        ExportTarget::Web,
    ] {
        assert!(name_collisions(target, &tokens).is_empty(), "{target:?}");
    }
}

#[test]
fn duplicate_compose_font_identifiers_fail_the_export() {
    let typography = |family: &str| json!({"fontFamily": family, "fontSize": 16, "fontWeight": 400, "lineHeight": 24});
    let tokens = tokens_with_entries(&[
        ("type.a", TokenType::Typography, typography("Inter")),
        ("type.b", TokenType::Typography, typography("INTER")),
    ]);
    let error = export_tokens(ExportTarget::Compose, &tokens).unwrap_err();
    assert_eq!(error.code, protodactyl_model::ErrorCode::InvalidValue);
    for needle in ["type.a", "type.b", "inter", "AppFonts"] {
        assert!(error.message.contains(needle), "{}", error.message);
    }
    assert!(export_tokens(ExportTarget::Flutter, &tokens).is_ok());
    assert!(export_tokens(ExportTarget::Web, &tokens).is_ok());
}

fn per_mode(kind: TokenType, light: Value, dark: Value) -> Token {
    Token {
        kind,
        value: TokenValue::PerMode(
            [("light".to_string(), light), ("dark".to_string(), dark)]
                .into_iter()
                .collect(),
        ),
    }
}

#[test]
fn non_color_tokens_that_differ_between_modes_are_reported_for_first_mode_targets() {
    let mut tokens = light_dark(&[("color.primary", TokenType::Color, json!("#111111"))]);
    tokens
        .set(
            "space.md",
            per_mode(TokenType::Dimension, json!(8), json!(12)),
        )
        .unwrap();
    tokens
        .set(
            "space.sm",
            per_mode(TokenType::Dimension, json!(4), json!(4)),
        )
        .unwrap();
    tokens
        .set(
            "color.accent",
            per_mode(TokenType::Color, json!("#111111"), json!("#222222")),
        )
        .unwrap();
    for target in [
        ExportTarget::Flutter,
        ExportTarget::Compose,
        ExportTarget::Rn,
    ] {
        assert_eq!(first_mode_only_tokens(target, &tokens), vec!["space.md"]);
    }
    assert!(first_mode_only_tokens(ExportTarget::Web, &tokens).is_empty());
}

fn elevation_tokens() -> Tokens {
    let mut tokens = light_dark(&[("color.shadow", TokenType::Color, json!("#000000"))]);
    tokens
        .set(
            "elevation.md",
            per_mode(
                TokenType::Shadow,
                json!([
                    { "color": "#0000001F", "offsetX": 0, "offsetY": 2, "blur": 8, "spread": 0 },
                    { "color": "#0000000F", "offsetX": 0, "offsetY": 1, "blur": 2, "spread": 0 }
                ]),
                json!([
                    { "color": "#00000066", "offsetX": 0, "offsetY": 2, "blur": 10, "spread": 0 }
                ]),
            ),
        )
        .unwrap();
    tokens
}

#[test]
fn shadow_tokens_export_per_target() {
    let tokens = elevation_tokens();
    let web = export_tokens(ExportTarget::Web, &tokens).unwrap();
    assert!(web.contains("--elevation-md: 0px 2px 8px 0px #0000001F, 0px 1px 2px 0px #0000000F;"));
    let flutter = export_tokens(ExportTarget::Flutter, &tokens).unwrap();
    assert!(flutter.contains(
        "BoxShadow(color: Color(0x1F000000), offset: Offset(0, 2), blurRadius: 8, spreadRadius: 0)"
    ));
    let compose = export_tokens(ExportTarget::Compose, &tokens).unwrap();
    assert!(compose.contains(
        "ProtodactylShadow(color = Color(0x1F000000), x = 0.dp, y = 2.dp, blur = 8.dp, spread = 0.dp)"
    ));
    let class = "data class ProtodactylShadow(val color: Color, val x: Dp, val y: Dp, val blur: Dp, val spread: Dp, val inset: Boolean = false)";
    assert_eq!(compose.matches(class).count(), 1);
    let rn = export_tokens(ExportTarget::Rn, &tokens).unwrap();
    assert!(rn.contains(
        "elevationMd: { boxShadow: \"0px 2px 8px 0px #0000001F, 0px 1px 2px 0px #0000000F\" }"
    ));
}

#[test]
fn shadow_tokens_export_each_mode_like_colors() {
    let tokens = elevation_tokens();
    let web = export_tokens(ExportTarget::Web, &tokens).unwrap();
    let dark = web
        .split("[data-theme=\"dark\"] {")
        .nth(1)
        .unwrap()
        .split('}')
        .next()
        .unwrap();
    assert!(dark.contains("--elevation-md: 0px 2px 10px 0px #00000066;"));
    let media = web
        .split("@media (prefers-color-scheme: dark)")
        .nth(1)
        .unwrap();
    assert!(media.contains("--elevation-md: 0px 2px 10px 0px #00000066;"));
    let flutter = export_tokens(ExportTarget::Flutter, &tokens).unwrap();
    assert!(flutter.contains("class AppShadows {"));
    assert!(flutter.contains("static const light = AppShadows("));
    assert!(flutter.contains("static const dark = AppShadows("));
    assert!(flutter.contains(
        "BoxShadow(color: Color(0x66000000), offset: Offset(0, 2), blurRadius: 10, spreadRadius: 0)"
    ));
    let compose = export_tokens(ExportTarget::Compose, &tokens).unwrap();
    assert!(compose.contains("object AppShadows {"));
    assert!(compose.contains("val light = AppShadowScheme("));
    assert!(compose.contains("val dark = AppShadowScheme("));
    assert!(
        compose.contains("val LocalAppShadows = staticCompositionLocalOf { AppShadows.light }")
    );
    assert!(compose.contains(
        "val AppShadows.elevationMd: List<ProtodactylShadow> @Composable get() = LocalAppShadows.current.elevationMd"
    ));
    let rn = export_tokens(ExportTarget::Rn, &tokens).unwrap();
    assert!(rn.contains("export const lightShadows = {"));
    assert!(rn.contains("export const darkShadows = {"));
    assert!(rn.contains("export function useShadows() {"));
    assert!(rn.contains("elevationMd: { boxShadow: \"0px 2px 10px 0px #00000066\" }"));
}

#[test]
fn shadow_colors_that_are_tokens_export_resolved_per_mode() {
    let mut tokens = light_dark(&[]);
    tokens
        .set(
            "color.shade",
            per_mode(TokenType::Color, json!("#112233"), json!("#445566")),
        )
        .unwrap();
    tokens
        .set(
            "elevation.sm",
            Token {
                kind: TokenType::Shadow,
                value: TokenValue::Single(
                    json!({ "color": "{color.shade}", "offsetX": 0, "offsetY": 1, "blur": 2, "spread": -1 }),
                ),
            },
        )
        .unwrap();
    let web = export_tokens(ExportTarget::Web, &tokens).unwrap();
    assert!(web.contains("--elevation-sm: 0px 1px 2px -1px #112233;"));
    assert!(web.contains("--elevation-sm: 0px 1px 2px -1px #445566;"));
}

#[test]
fn inset_shadows_export_per_target() {
    let mut tokens = light_dark(&[]);
    tokens
        .set(
            "elevation.well",
            Token {
                kind: TokenType::Shadow,
                value: TokenValue::Single(json!([
                    { "color": "#00000033", "offsetX": 0, "offsetY": 1, "blur": 3, "spread": 0, "inset": true },
                    { "color": "#00000011", "offsetX": 0, "offsetY": 4, "blur": 8, "spread": 0 }
                ])),
            },
        )
        .unwrap();
    let web = export_tokens(ExportTarget::Web, &tokens).unwrap();
    assert!(
        web.contains(
            "--elevation-well: inset 0px 1px 3px 0px #00000033, 0px 4px 8px 0px #00000011;"
        )
    );
    let rn = export_tokens(ExportTarget::Rn, &tokens).unwrap();
    assert!(rn.contains(
        "elevationWell: { boxShadow: \"inset 0px 1px 3px 0px #00000033, 0px 4px 8px 0px #00000011\" }"
    ));
    let compose = export_tokens(ExportTarget::Compose, &tokens).unwrap();
    assert!(compose.contains(
        "ProtodactylShadow(color = Color(0x33000000), x = 0.dp, y = 1.dp, blur = 3.dp, spread = 0.dp, inset = true)"
    ));
    assert!(compose.contains(
        "ProtodactylShadow(color = Color(0x11000000), x = 0.dp, y = 4.dp, blur = 8.dp, spread = 0.dp)"
    ));
    let flutter = export_tokens(ExportTarget::Flutter, &tokens).unwrap();
    assert!(flutter.contains("final List<BoxShadow> elevationWell;"));
    assert!(flutter.contains("final List<BoxShadow> elevationWellInset;"));
    assert!(flutter.contains(
        "elevationWellInset: [BoxShadow(color: Color(0x33000000), offset: Offset(0, 1), blurRadius: 3, spreadRadius: 0)]"
    ));
}

#[test]
fn shadow_tokens_are_not_reported_as_first_mode_only() {
    let tokens = elevation_tokens();
    for target in [
        ExportTarget::Flutter,
        ExportTarget::Compose,
        ExportTarget::Rn,
    ] {
        assert!(first_mode_only_tokens(target, &tokens).is_empty());
    }
}

#[test]
fn projects_without_shadow_tokens_export_no_shadow_symbols() {
    let tokens = load_basic();
    for target in [
        ExportTarget::Flutter,
        ExportTarget::Compose,
        ExportTarget::Rn,
        ExportTarget::Web,
    ] {
        let output = export_tokens(target, &tokens).unwrap();
        assert!(!output.to_lowercase().contains("shadow"));
    }
}
